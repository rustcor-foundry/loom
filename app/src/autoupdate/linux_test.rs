use super::*;

#[test]
fn test_repo_name() {
    assert_eq!(repo_name(Channel::Dev), "loom-dev");
    assert_eq!(repo_name(Channel::Stable), "loom");
    assert_eq!(repo_name(Channel::Local), "loom-local");
    assert_eq!(repo_name(Channel::Oss), "loom-oss");
}
