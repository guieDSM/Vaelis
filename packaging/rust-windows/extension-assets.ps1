# Shared by the Windows packages, standalone ZIP and Linux archive.
$extensionRuntimeFiles = @(
    'manifest.json', 'background.js', 'popup.html', 'popup.css', 'popup.js',
    'icon.png', 'icon16.png', 'icon32.png', 'icon48.png',
    '_locales/en/messages.json', '_locales/ru/messages.json', 'README.md'
)
$extensionSource = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../../tools/chrome-route-capture'))

function Assert-ExtensionDirectory {
    param([Parameter(Mandatory)][string]$Path, [switch]$Create)
    # Check ancestors before creating or reading anything through a junction.
    $full = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Path)
    $parent = [IO.Directory]::GetParent($full)
    if ($parent) { Assert-ExtensionDirectory -Path $parent.FullName -Create:$Create }
    if ($Create -and -not (Test-Path -LiteralPath $full)) {
        [void][IO.Directory]::CreateDirectory($full)
    }
    $item = Get-Item -LiteralPath $full -Force -ErrorAction Stop
    if (-not $item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Expected a regular directory: $full"
    }
}

function Assert-ExtensionAssets {
    param([Parameter(Mandatory)][string]$Root, [switch]$AllowExtraFiles)
    Set-StrictMode -Version Latest
    $ErrorActionPreference = 'Stop'
    Assert-ExtensionDirectory -Path $Root
    $directories = @('_locales', '_locales/en', '_locales/ru')
    foreach ($relative in $directories) {
        Assert-ExtensionDirectory -Path (Join-Path $Root $relative)
    }
    foreach ($relative in $extensionRuntimeFiles) {
        $path = Join-Path $Root $relative
        $file = Get-Item -LiteralPath $path -Force
        if ($file -isnot [IO.FileInfo] -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            $file.Length -eq 0) {
            throw "Expected a non-empty regular extension file: $path"
        }
    }
    if (-not $AllowExtraFiles) {
        # Inspect only the validated directories. Never recurse into an unexpected link.
        foreach ($dir in @('') + $directories) {
            $prefix = if ($dir) { "$dir/" } else { '' }
            foreach ($item in Get-ChildItem -LiteralPath (Join-Path $Root $dir) -Force) {
                if (($prefix + $item.Name) -cnotin ($extensionRuntimeFiles + $directories)) {
                    throw "Unexpected staged extension entry: $($item.FullName)"
                }
            }
        }
    }

    $manifestPath = Join-Path $Root 'manifest.json'
    $manifest = Get-Content -LiteralPath $manifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($manifest.manifest_version -ne 3 -or $manifest.default_locale -cne 'ru' -or
        $manifest.background.service_worker -cne 'background.js' -or
        $manifest.action.default_popup -cne 'popup.html' -or
        $manifest.version -isnot [string] -or
        $manifest.version -notmatch '^(0|[1-9][0-9]{0,4})(\.(0|[1-9][0-9]{0,4})){0,3}$') {
        throw "Invalid extension manifest: $manifestPath"
    }
    $parts = [int[]]($manifest.version.Split('.'))
    $maximum = ($parts | Measure-Object -Maximum).Maximum
    if ($maximum -lt 1 -or $maximum -gt 65535) {
        throw "Invalid Chrome extension version: $($manifest.version)"
    }
    foreach ($icons in @($manifest.icons, $manifest.action.default_icon)) {
        if (@($icons.PSObject.Properties.Name).Count -ne 4 -or $icons.'16' -cne 'icon16.png' -or
            $icons.'32' -cne 'icon32.png' -or $icons.'48' -cne 'icon48.png' -or $icons.'128' -cne 'icon.png') {
            throw "Unexpected icon references: $manifestPath"
        }
    }
    foreach ($locale in 'ru', 'en') {
        $path = Join-Path $Root "_locales/$locale/messages.json"
        $messages = Get-Content -LiteralPath $path -Raw -Encoding UTF8 | ConvertFrom-Json
        foreach ($reference in $manifest.name, $manifest.description, $manifest.action.default_title) {
            if ($reference -cnotmatch '^__MSG_([a-zA-Z0-9_]+)__$' -or
                [string]::IsNullOrWhiteSpace($messages.($Matches[1]).message)) {
                throw "Invalid locale reference '$reference' in $path"
            }
        }
    }
    Write-Verbose "Verified Chrome extension $($manifest.version) in $Root"
}

function Copy-ExtensionAssets {
    param([Parameter(Mandatory)][string]$Destination, [string]$Source = $extensionSource)
    $ErrorActionPreference = 'Stop'
    Assert-ExtensionAssets -Root $Source -AllowExtraFiles
    $Destination = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Destination)
    Assert-ExtensionDirectory -Path $Destination -Create
    if (Get-ChildItem -LiteralPath $Destination -Force) {
        throw "Extension destination must be empty: $Destination"
    }
    foreach ($relative in $extensionRuntimeFiles) {
        $target = Join-Path $Destination $relative
        $sourceFile = Join-Path $Source $relative
        [void][IO.Directory]::CreateDirectory((Split-Path -Parent $target))
        Copy-Item -LiteralPath $sourceFile -Destination $target
        if ((Get-FileHash -LiteralPath $sourceFile -Algorithm SHA256).Hash -ne
            (Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash) {
            throw "Extension copy mismatch: $relative"
        }
    }
    Assert-ExtensionAssets -Root $Destination
}

function New-ExtensionZip {
    param([Parameter(Mandatory)][string]$Root, [Parameter(Mandatory)][string]$Archive)
    $ErrorActionPreference = 'Stop'
    Assert-ExtensionAssets -Root $Root
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::Open($Archive, [IO.Compression.ZipArchiveMode]::Create)
    try {
        # Use forward slashes even on Windows PowerShell 5.1.
        foreach ($relative in $extensionRuntimeFiles) {
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                $zip, (Join-Path $Root $relative), $relative
            )
        }
    }
    finally { $zip.Dispose() }
    Assert-ExtensionZip -Archive $Archive -Root $Root
}

function Assert-ExtensionZip {
    param(
        [Parameter(Mandatory)][string]$Archive,
        [Parameter(Mandatory)][string]$Root,
        [string]$Prefix = ''
    )
    $ErrorActionPreference = 'Stop'
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead($Archive)
    try {
        $remaining = [Collections.Generic.HashSet[string]]::new([string[]]$extensionRuntimeFiles)
        foreach ($entry in $zip.Entries) {
            if (-not $entry.FullName.StartsWith($Prefix, [StringComparison]::Ordinal)) { continue }
            $relative = $entry.FullName.Substring($Prefix.Length)
            if (-not $remaining.Remove($relative)) {
                throw "Unexpected or duplicate extension ZIP entry: $($entry.FullName)"
            }
            $stream = $entry.Open()
            try { $actual = (Get-FileHash -Algorithm SHA256 -InputStream $stream).Hash }
            finally { $stream.Dispose() }
            if ($actual -ne (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $Root $relative)).Hash) {
                throw "Extension ZIP hash mismatch: $relative"
            }
        }
        if ($remaining.Count) { throw "Missing extension ZIP entries: $($remaining -join ', ')" }
    }
    finally { $zip.Dispose() }
}
