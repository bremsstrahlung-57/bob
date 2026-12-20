#[cfg(windows)]
fn main() {
    use bob_shell_integration::clipboard;
    assert_eq!(
        std::env::var("RUNNER_ENVIRONMENT").as_deref(),
        Ok("github-hosted")
    );
    let mut args = std::env::args_os().skip(1);
    let mode = args.next().unwrap();
    let cut = args.next().unwrap() == "cut";
    let path = std::path::PathBuf::from(args.next().unwrap());
    let paths = vec![path];
    if mode == "write" {
        clipboard::write(&paths, cut).unwrap()
    } else {
        assert_eq!(clipboard::read().unwrap(), (paths, cut))
    }
}
#[cfg(not(windows))]
fn main() {}
