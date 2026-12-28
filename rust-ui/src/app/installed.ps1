
[Console]::OutputEncoding = [Text.UTF8Encoding]::new()
$ErrorActionPreference = 'SilentlyContinue'
$timer = [Diagnostics.Stopwatch]::StartNew()
$queue = [Collections.Queue]::new()
function Add-ScanRoot($path, $depth, $kind) {
    if ($path -match '^[A-Za-z]:[\\/]' -and $queue.Count -lt 3000) {
        $queue.Enqueue(@($path, $depth, $kind))
    }
}
$shell = New-Object -ComObject WScript.Shell
Add-ScanRoot ([Environment]::GetFolderPath('Programs')) 4 'menu'
Add-ScanRoot ([Environment]::GetFolderPath('CommonPrograms')) 4 'menu'
$steam = (Get-ItemProperty 'HKCU:\Software\Valve\Steam').SteamPath
if (!$steam) { $steam = "${env:ProgramFiles(x86)}\Steam" }
Add-ScanRoot "$steam\steamapps\common" 5 'steam'
Get-Content -LiteralPath "$steam\steamapps\libraryfolders.vdf" -Encoding UTF8 -TotalCount 2048 | ForEach-Object {
    # Older clients store library paths directly under numeric keys.
    if ($_ -match '^\s*"(?:path|[0-9]+)"\s+"([A-Za-z]:[\\/][^"]*)"') {
        Add-ScanRoot ($Matches[1].Replace('\\','\') + '\steamapps\common') 5 'steam'
    }
}
foreach ($root in @("$env:LOCALAPPDATA\Programs","$env:LOCALAPPDATA\Discord","$env:APPDATA\Telegram Desktop","$env:LOCALAPPDATA\Google\Chrome\Application",$env:ProgramFiles,${env:ProgramFiles(x86)})) {
    Add-ScanRoot $root 3 'app'
}
$seen = @{}
$count = 0
while ($queue.Count -and $count -lt 2048 -and $timer.Elapsed.TotalSeconds -lt 12) {
    $dir,$depth,$kind = $queue.Dequeue()
    if ($seen[$dir]) { continue }
    $seen[$dir] = $true
    $items = Get-ChildItem -LiteralPath $dir | Select-Object -First 512
    foreach ($item in $items) {
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        if ($item.PSIsContainer) {
            if ($depth -gt 0) { Add-ScanRoot $item.FullName ($depth - 1) $kind }
            continue
        }
        if ($kind -eq 'menu' -and $item.Extension -eq '.lnk') {
            $target = $shell.CreateShortcut($item.FullName).TargetPath
            if ($target -match '^[A-Za-z]:\\.+\.exe$') { "$($item.BaseName)`t$target"; $count++ }
        } elseif ($item.Extension -eq '.exe' -and $item.BaseName -notmatch '^(unins|uninstall|setup|crashpad)') {
            $name = if ($kind -eq 'steam') { 'Steam - ' + $item.BaseName } else { $item.Directory.Name }
            "$name`t$($item.FullName)"
            $count++
        }
    }
}
