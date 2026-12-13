use reel_app::bench::{self, Job};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let job = match bench::parse(&args) {
        Ok(j) => j,
        Err(e) => {
            eprintln!("{e}\n\n{}", bench::USAGE);
            return ExitCode::from(2);
        }
    };
    let mut say = |s: String| println!("{s}");
    let done = match job {
        Job::Help => {
            println!("{}", bench::USAGE);
            Ok(())
        }
        Job::Engine { rate, seconds, blocks } => {
            println!("Engine bench, no device: {rate} Hz, {seconds} s timed per block size, after 1 s untimed");
            println!("{}", bench::HEADER);
            for b in blocks {
                println!("{}", bench::engine(rate, b, seconds).row());
            }
            Ok(())
        }
        Job::Measure { seconds } => {
            let nanos =
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
            let scratch = std::env::temp_dir().join(format!("reelsynth-measure-{}-{nanos}", std::process::id()));
            match std::fs::create_dir(&scratch) {
                Ok(()) => {
                    let r = bench::measure(seconds, &scratch, &mut say);
                    let _ = std::fs::remove_dir(&scratch);
                    r
                }
                Err(e) => Err(format!("{}: {e}", scratch.display())),
            }
        }
        Job::List => reel_audio::list_outputs().map(|list| {
            for d in list {
                println!("{}\t{}\t{}", d.id, d.label, d.detail);
            }
        }),
        Job::Device { opts, seconds } => bench::device(&opts, seconds, &mut say),
        Job::Listen(dir) => reel_app::listen::write(&dir).map(|lines| {
            println!("Listening set in {}:", dir.display());
            for l in lines {
                println!("  {l}");
            }
        }),
        Job::Icons(dir) => reel_app::icon::write_pngs(&dir).map(|w| {
            for p in w {
                println!("wrote {}", p.display());
            }
        }),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}
