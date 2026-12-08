//! Source identity for release archives, which intentionally omit Git metadata.
pub(crate) fn source_revision(value: Option<&str>) -> Result<Option<String>, String> {
    let Some(value) = value.filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if value.len() != 40 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(
            "LIGHTHOUSE_SOURCE_REVISION must be a full 40-character hexadecimal Git commit".into(),
        );
    }
    Ok(Some(value.to_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absent_revision_preserves_git_discovery() {
        assert_eq!(source_revision(None), Ok(None));
        assert_eq!(source_revision(Some("")), Ok(None));
    }

    #[test]
    fn full_revision_is_normalized_without_losing_identity() {
        let revision = "ABCDEF0123456789abcdef0123456789ABCDEF01";
        assert_eq!(
            source_revision(Some(revision)),
            Ok(Some(revision.to_ascii_lowercase()))
        );
    }

    #[test]
    fn reject_partial_whitespace_nonhex_and_unicode_revisions() {
        for value in [
            "abc1234",
            "HEAD",
            "unknown",
            "000000000000000000000000000000000000000g",
            " 0000000000000000000000000000000000000000",
            "0000000000000000000000000000000000000000\n",
            "é000000000000000000000000000000000000000",
        ] {
            assert!(source_revision(Some(value)).is_err(), "{value:?}");
        }
    }
}
