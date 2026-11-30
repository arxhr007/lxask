use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, Stdio};

#[test]
fn catalogue_output_exits_cleanly_when_the_reader_is_gone() {
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../secask/secask-pack.json");
    for args in [&["sec", "--list-tools"][..], &["sec", "--tool", "file"]] {
        let (writer, reader) = UnixStream::pair().unwrap();
        drop(reader);
        let output = Command::new(env!("CARGO_BIN_EXE_lxask"))
            .args(args)
            .env("LXASK_SEC_PACK", &pack)
            .stdout(Stdio::from(OwnedFd::from(writer)))
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        assert!(output.stderr.is_empty());
    }
}
