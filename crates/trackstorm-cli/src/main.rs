use std::io::{BufReader, stderr, stdin, stdout};
use trackstorm_cli::{Env, Terminal, run};

fn main() {
    let code = run(
        std::env::args_os(),
        &Env::from_process(),
        &mut Terminal {
            input: &mut BufReader::new(stdin()),
            out: &mut stdout().lock(),
            err: &mut stderr().lock(),
        },
    );
    std::process::exit(code);
}
