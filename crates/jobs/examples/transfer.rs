use std::{io, path::PathBuf, time::Instant};
fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let source = PathBuf::from(args.next().expect("source"));
    let dest = PathBuf::from(args.next().expect("unused destination"));
    let start = Instant::now();
    let op = bob_jobs::transfer(
        &source,
        &dest,
        false,
        bob_jobs::Conflict::Stop,
        &mut |_, _| Ok(()),
    )?;
    let elapsed = start.elapsed();
    op.verify_copy(&source, &mut || Ok(()))?;
    println!("elapsed_ns={}", elapsed.as_nanos());
    Ok(())
}
