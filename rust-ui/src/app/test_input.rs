use crate::{
    core_client::dto::{Secret, TestKind, remote_url},
    i18n::Lang,
};

pub(super) fn custom_label(l: Lang) -> &'static str {
    l.t(
        "Свой HTTPS URL (необязательно)",
        "Custom HTTPS URL (optional)",
    )
}

/// An omitted URL delegates latency and transfer endpoints to the core.
pub(crate) fn validate_url(
    kind: TestKind,
    input: Option<&str>,
    lang: Lang,
) -> Result<Option<Secret>, &'static str> {
    match (kind, input) {
        (TestKind::Download | TestKind::Upload, None | Some("")) => Ok(None),
        (TestKind::Tcp | TestKind::Url, None) => Ok(None),
        (TestKind::Tcp, Some(_)) => Err(lang.t(
            "Для TCP-проверки URL не используется.",
            "TCP tests do not accept a URL.",
        )),
        (_, None | Some("")) => Err(lang.t(
            "Укажите HTTPS URL для проверки.",
            "Enter an HTTPS URL for this test.",
        )),
        (_, Some(input)) => {
            remote_url(input).map_err(|_| {
                lang.t(
                    "Укажите допустимый HTTPS URL без учётных данных, фрагмента и пробелов.",
                    "Enter a valid HTTPS URL without credentials, a fragment, or whitespace.",
                )
            })?;
            Ok(Some(Secret(input.to_owned())))
        }
    }
}

pub(crate) fn endpoint_hint(kind: TestKind, lang: Lang) -> Option<&'static str> {
    Some(match kind {
        TestKind::Tcp => return None,
        TestKind::Url => lang.t(
            "Без URL используется адрес проверки из настроек.",
            "Leave the URL empty to use the test address from Settings.",
        ),
        TestKind::ExitIp => lang.t(
            "Сервис получит внешний IP профиля и должен вернуть JSON с полем ip и необязательным полем country_code.",
            "The service receives the profile’s exit IP and must return JSON with ip and optional country_code.",
        ),
        TestKind::Download | TestKind::Upload => lang.t(
            "Оставьте поле пустым, чтобы использовать встроенные серверы спидтеста.",
            "Leave this field blank to use the built-in speed test servers.",
        ),
    })
}

/// Returns (download bytes, upload bytes) for speed tests, excluding protocol overhead.
/// Keep per-profile limits in sync with vaelis-net diagnostics.
pub(crate) fn transfer_budget(kind: TestKind, profiles: usize) -> Option<(u64, u64)> {
    let count = u64::try_from(profiles).unwrap_or(u64::MAX);
    match kind {
        TestKind::Download => Some((count.saturating_mul(32 * 1024 * 1024), 0)),
        TestKind::Upload => Some((0, count.saturating_mul(4 * 1024 * 1024))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_all_kinds_in_both_languages() {
        for lang in [Lang::Ru, Lang::En] {
            let url = "https://probe.test/";
            assert!(validate_url(TestKind::Tcp, None, lang).unwrap().is_none());
            assert!(validate_url(TestKind::Tcp, Some(url), lang).is_err());
            assert!(validate_url(TestKind::Tcp, Some(""), lang).is_err());
            assert!(validate_url(TestKind::Url, None, lang).unwrap().is_none());
            assert!(validate_url(TestKind::ExitIp, None, lang).is_err());
            for kind in [TestKind::Download, TestKind::Upload] {
                for input in [None, Some("")] {
                    assert!(matches!(validate_url(kind, input, lang), Ok(None)));
                }
                assert!(endpoint_hint(kind, lang).is_some_and(|s| {
                    s.contains("встроенные") || s.contains("built-in")
                }));
            }
            for kind in [
                TestKind::Url,
                TestKind::ExitIp,
                TestKind::Download,
                TestKind::Upload,
            ] {
                assert_eq!(validate_url(kind, Some(url), lang).unwrap().unwrap().0, url);
                assert!(validate_url(kind, Some("http://probe.test/"), lang).is_err());
                assert!(validate_url(kind, Some("https://probe.test/ "), lang).is_err());
                if matches!(kind, TestKind::Url | TestKind::ExitIp) {
                    assert!(validate_url(kind, Some(""), lang).is_err());
                }
                assert!(endpoint_hint(kind, lang).is_some());
            }
        }
        assert_ne!(
            validate_url(TestKind::ExitIp, None, Lang::Ru).err(),
            validate_url(TestKind::ExitIp, None, Lang::En).err(),
        );
    }

    #[test]
    fn estimates_batch_payload() {
        assert_eq!(
            transfer_budget(TestKind::Download, 3),
            Some((96 * 1024 * 1024, 0))
        );
        assert_eq!(
            transfer_budget(TestKind::Upload, 3),
            Some((0, 12 * 1024 * 1024))
        );
        assert_eq!(transfer_budget(TestKind::ExitIp, 3), None);
    }
}
