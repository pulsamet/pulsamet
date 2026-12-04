use std::path::Path;

use laravel::console::{Console, Shutdown, command};
use laravel::process::{Output, OutputKind, Process};
use laravel::stream::StreamExt;
use laravel::task;
use laravel::time::ToSpan;

const SERVICES: [(&str, &str); 3] = [
    ("serveur web", "serve"),
    ("worker", "queue:work"),
    ("planificateur", "schedule:work"),
];

/// Apply the migrations, then run the web server, the queue worker and the scheduler in one container.
///
/// Each process restarts if it stops. They are separate processes so a crash in one does not take
/// down the others, and so the Resources page still reports each one on its own.
#[command("start", long_running)]
pub async fn start(console: &mut Console) -> laravel::Result<u8> {
    let shutdown = console.trap_shutdown()?;
    let program = std::env::current_exe()?;

    for migration in [vec!["migrate", "--force"], vec!["clickhouse:migrate"]] {
        let mut command = vec![program.display().to_string()];
        command.extend(migration.into_iter().map(str::to_owned));
        let result = Process::new(command)
            .forever()
            .quietly()
            .on_output(forward)
            .run()
            .await?;
        if result.failed() {
            return Ok(1);
        }
    }

    task::join!(
        supervise(&program, SERVICES[0], shutdown.clone()),
        supervise(&program, SERVICES[1], shutdown.clone()),
        supervise(&program, SERVICES[2], shutdown.clone()),
    );

    Ok(0)
}

async fn supervise(program: &Path, (name, argument): (&str, &str), shutdown: Shutdown) {
    while !shutdown.is_requested() {
        let mut process = match Process::new([program.display().to_string(), argument.to_owned()])
            .forever()
            .quietly()
            .start()
        {
            Ok(process) => process,
            Err(error) => {
                eprintln!("Impossible de démarrer le {name} : {error}");
                pause(&shutdown).await;
                continue;
            }
        };

        let mut output = process.chunks();
        let stopping = loop {
            task::select! {
                chunk = output.next() => match chunk {
                    Some(chunk) => forward(&chunk),
                    None => break false,
                },
                () = shutdown.wait() => break true,
            }
        };

        if stopping {
            process.stop(25.seconds()).await.ok();
            return;
        }

        let code = process.wait().await.ok().and_then(|result| result.exit_code());
        eprintln!(
            "Le {name} s'est arrêté (code {}), redémarrage dans 5 secondes.",
            code.map_or_else(|| "inconnu".to_owned(), |code| code.to_string())
        );
        pause(&shutdown).await;
    }
}

async fn pause(shutdown: &Shutdown) {
    task::select! {
        () = task::sleep(5.seconds()) => {},
        () = shutdown.wait() => {},
    }
}

fn forward(output: &Output) {
    match output.kind() {
        OutputKind::Stdout => print!("{}", output.text()),
        OutputKind::Stderr => eprint!("{}", output.text()),
    }
}
