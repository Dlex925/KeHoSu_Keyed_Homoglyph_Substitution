use clap::{Parser, Subcommand};
use kehosu::{Error, carrier_count, embed, extract, keygen, skeleton, stable_carrier_count};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Keygen {
        #[arg(short, long)]
        out: PathBuf,
    },

    Capacity {
        #[arg(short, long)]
        input: PathBuf,
    },

    Embed {
        #[arg(short, long)]
        key: PathBuf,
        #[arg(long)]
        pid: u8,
        #[arg(long)]
        uid: u32,
        #[arg(short, long)]
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
    },

    Extract {
        #[arg(short, long)]
        key: PathBuf,
        #[arg(short, long)]
        input: PathBuf,
    },

    Strip {
        #[arg(short, long)]
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
    },

    Roundtrip {
        #[arg(short, long)]
        key: PathBuf,

        #[arg(short, long)]
        before: PathBuf,

        #[arg(short, long)]
        after: PathBuf,
    },
}

fn read(path: &Path) -> Result<String, Error> {
    fs::read_to_string(path).map_err(|e| Error::File(path.display().to_string(), e))
}

fn write(path: &Path, text: &str) -> Result<(), Error> {
    fs::write(path, text).map_err(|e| Error::File(path.display().to_string(), e))
}

fn read_key(path: &Path) -> Result<[u8; 32], Error> {
    let hex = read(path)?;
    hex::decode(hex.trim())
        .map_err(|_| Error::BadKey)?
        .try_into()
        .map_err(|_| Error::BadKey)
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Error> {
    match Cli::parse().command {
        Command::Keygen { out } => {
            #[cfg(unix)]
            {
                use std::io::Write;
                use std::os::unix::fs::OpenOptionsExt;
                let mut f = fs::OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .mode(0o600)
                    .open(&out)
                    .map_err(|e| Error::File(out.display().to_string(), e))?;
                writeln!(f, "{}", hex::encode(keygen()))
                    .map_err(|e| Error::File(out.display().to_string(), e))?;
            }
            #[cfg(not(unix))]
            write(&out, &format!("{}\n", hex::encode(keygen())))?;
        }
        Command::Capacity { input } => {
            let text = read(&input)?;
            let letters = text.chars().filter(|c| c.is_alphabetic()).count();
            let carriers = carrier_count(&text);
            println!("characters  {}", text.chars().count());
            println!("letters     {letters}");
            println!("carriers    {carriers}");
            println!("alpha       {:.4}", carriers as f64 / letters.max(1) as f64);
            println!("bits each   1.0000");
            println!("capacity    {carriers:.1} bits");
            let stable = stable_carrier_count(&text);
            println!("embed uses  {stable}");
            println!("embed alpha {:.4}", stable as f64 / letters.max(1) as f64);
        }
        Command::Embed {
            key,
            pid,
            uid,
            input,
            output,
        } => {
            let text = read(&input)?;
            write(&output, &embed(&read_key(&key)?, pid, uid, &text)?)?;
        }
        Command::Extract { key, input } => {
            let text = read(&input)?;
            let (pid, uid) = extract(&read_key(&key)?, &text)?;
            println!("pid={pid} uid={uid}");
        }
        Command::Strip { input, output } => {
            write(&output, &skeleton(&read(&input)?))?;
        }
        Command::Roundtrip { key, before, after } => {
            let (was, now) = (read(&before)?, read(&after)?);
            println!(
                "identifier  {}",
                match extract(&read_key(&key)?, &now) {
                    Ok((pid, uid)) => format!("pid={pid} uid={uid}"),
                    Err(e) => format!("lost ({e})"),
                }
            );
            println!(
                "rendered    {}",
                match skeleton(&was) == skeleton(&now) {
                    true => "identical",
                    false => "CHANGED: the channel altered the visible text, not just the mark",
                }
            );
            println!(
                "characters  {} -> {}",
                was.chars().count(),
                now.chars().count()
            );
            println!(
                "carriers    {} -> {}",
                stable_carrier_count(&was),
                stable_carrier_count(&now)
            );

            if was.chars().count() != now.chars().count() {
                println!(
                    "code points  not comparable: the length changed, so every \
                     position after the first insertion or deletion is shifted"
                );
            } else {
                let moved: Vec<(usize, char, char)> = was
                    .chars()
                    .zip(now.chars())
                    .enumerate()
                    .filter(|(_, (a, b))| a != b)
                    .map(|(i, (a, b))| (i, a, b))
                    .collect();
                println!("code points {} changed in place", moved.len());
                for (i, a, b) in moved.iter().take(5) {
                    println!("  at {i}: U+{:04X} -> U+{:04X}", *a as u32, *b as u32);
                }
                if moved.len() > 5 {
                    println!("  ... and {} more", moved.len() - 5);
                }
            }
        }
    }
    Ok(())
}
