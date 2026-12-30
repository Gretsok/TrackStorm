//! Où en sont des branches sur GitHub, demandé à GitHub CLI (`gh`).
//!
//! C'est `gh` qui connaît le compte de la personne et garde son token : TrackStorm ne le demande,
//! ne le voit et ne l'écrit jamais. La connexion appartient donc à ce poste, pas au projet.

use serde_json::Value;
use std::{
    collections::BTreeMap,
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use trackstorm_core::github_repository;

pub const INSTALL_PAGE: &str = "https://cli.github.com";
/// À lancer dans un terminal, une fois par ordinateur.
pub const LOGIN: &str = "gh auth login";

const TIMEOUT: Duration = Duration::from_secs(20);
/// Branches demandées d'un coup.
const PER_QUERY: usize = 40;

/// Pourquoi GitHub ne répond pas à ce poste.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// `gh` n'est pas installé.
    NoCli,
    /// `gh` n'est relié à aucun compte, ou son token n'est plus bon.
    SignedOut,
    /// Le compte relié ne voit pas ce dépôt.
    Forbidden,
    /// Hors ligne, ou GitHub en panne : la personne n'y peut rien.
    Unreachable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PullState {
    Draft,
    Open,
    Merged,
    Closed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PullRequest {
    pub number: i64,
    pub state: PullState,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BranchState {
    /// Elle est sur GitHub. Une branche fusionnée en est souvent retirée.
    pub exists: bool,
    /// La plus récente demande de fusion de cette branche.
    pub pull_request: Option<PullRequest>,
}

pub type Branches = BTreeMap<String, BranchState>;

/// Demande à GitHub où en sont ces branches de `repository`. Lent : jamais dans le fil de
/// l'interface.
pub fn branches(repository: &str, names: &[String]) -> Result<Branches, Access> {
    let Some((owner, name)) = github_repository(repository).and_then(|r| r.split_once('/')) else {
        return Err(Access::Forbidden);
    };
    let mut all = Branches::new();
    // Même sans branche, on demande une fois : c'est ainsi qu'on sait si ce poste a accès.
    let mut groups: Vec<_> = names.chunks(PER_QUERY).collect();
    if groups.is_empty() {
        groups.push(&[]);
    }
    for names in groups {
        let mut arguments = vec![
            "api".into(),
            "graphql".into(),
            "--hostname=github.com".into(),
            format!("-fquery={}", query(names.len())),
            format!("-fowner={owner}"),
            format!("-fname={name}"),
        ];
        // Des variables, jamais du texte dans la requête. `-f` : jamais lues comme un fichier.
        let variables = names.iter().enumerate();
        arguments.extend(variables.map(|(i, name)| format!("-fb{i}={name}")));
        all.extend(understand(&run(&arguments)?, names)?);
    }
    Ok(all)
}

fn query(count: usize) -> String {
    let mut variables = String::from("$owner:String!,$name:String!");
    let mut fields = String::from("id");
    for i in 0..count {
        variables.push_str(&format!(",$b{i}:String!"));
        fields.push_str(&format!(
            " r{i}:ref(qualifiedName:$b{i}){{id}} \
             p{i}:pullRequests(headRefName:$b{i},first:5,\
             orderBy:{{field:CREATED_AT,direction:DESC}})\
             {{nodes{{number state isDraft isCrossRepository}}}}"
        ));
    }
    format!("query({variables}){{repository(owner:$owner,name:$name){{{fields}}}}}")
}

struct Answer {
    code: Option<i32>,
    output: Vec<u8>,
    errors: Vec<u8>,
}

fn understand(answer: &Answer, names: &[String]) -> Result<Branches, Access> {
    let json: Value = serde_json::from_slice(&answer.output).unwrap_or_default();
    let repository = &json["data"]["repository"];
    if !repository.is_object() {
        return Err(refusal(answer, &json));
    }
    let state = |i: usize| {
        let pulls = repository[format!("p{i}")]["nodes"].as_array();
        // Une demande venue d'une copie du dépôt porte sur une autre branche du même nom.
        let ours = pulls.into_iter().flatten().find_map(|pull| {
            let ours = pull["isCrossRepository"] == false;
            let state = match pull["state"].as_str()? {
                "MERGED" => PullState::Merged,
                "CLOSED" => PullState::Closed,
                _ if pull["isDraft"] == true => PullState::Draft,
                _ => PullState::Open,
            };
            let number = pull["number"].as_i64()?;
            ours.then_some(PullRequest { number, state })
        });
        BranchState {
            exists: repository[format!("r{i}")].is_object(),
            pull_request: ours,
        }
    };
    let all = names.iter().enumerate();
    Ok(all.map(|(i, name)| (name.clone(), state(i))).collect())
}

/// Pourquoi il n'y a pas de réponse. `gh` finit avec le code 4 quand il n'a pas de compte.
fn refusal(answer: &Answer, json: &Value) -> Access {
    let said = String::from_utf8_lossy(&answer.errors);
    let kinds = json["errors"].as_array().into_iter().flatten();
    let mut kinds = kinds.filter_map(|error| error["type"].as_str());
    if answer.code == Some(4) || said.contains("HTTP 401") {
        Access::SignedOut
    } else if said.contains("HTTP 403")
        || kinds.any(|k| ["NOT_FOUND", "FORBIDDEN", "INSUFFICIENT_SCOPES"].contains(&k))
    {
        Access::Forbidden
    } else {
        Access::Unreachable
    }
}

/// Les endroits où `gh` s'installe. Une application ouverte depuis un menu n'a pas toujours le
/// `PATH` d'un terminal, ni celui d'après l'installation.
fn programs() -> Vec<PathBuf> {
    let mut all = vec![PathBuf::from("gh")];
    if cfg!(windows) {
        for (variable, place) in [
            ("ProgramFiles", "GitHub CLI/gh.exe"),
            ("LOCALAPPDATA", "Microsoft/WinGet/Links/gh.exe"),
        ] {
            all.extend(std::env::var_os(variable).map(|f| PathBuf::from(f).join(place)));
        }
    } else {
        let places = ["/opt/homebrew/bin/gh", "/usr/local/bin/gh", "/usr/bin/gh"];
        all.extend(places.map(PathBuf::from));
    }
    all
}

fn run(arguments: &[String]) -> Result<Answer, Access> {
    for program in programs() {
        let mut command = Command::new(program);
        command
            .args(arguments)
            .env("GH_PROMPT_DISABLED", "1")
            .env("GH_NO_UPDATE_NOTIFIER", "1")
            .env("NO_COLOR", "1")
            // `GH_DEBUG` ferait écrire les échanges, token compris.
            .env_remove("GH_DEBUG")
            .stdin(Stdio::null());
        match output(command, TIMEOUT) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            answer => return answer.map_err(|_| Access::Unreachable),
        }
    }
    Err(Access::NoCli)
}

/// Lance un programme et attend sa réponse, mais pas plus que `limit`.
fn output(mut command: Command, limit: Duration) -> std::io::Result<Answer> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// Sans lui, une fenêtre noire s'ouvrirait un instant à chaque demande.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    // Lus pendant qu'il tourne : un programme dont personne ne lit la sortie se bloque.
    fn reader(from: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut from) = from {
                let _ = from.read_to_end(&mut bytes);
            }
            bytes
        })
    }
    let (output, errors) = (reader(child.stdout.take()), reader(child.stderr.take()));
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    Ok(Answer {
        code: status.code(),
        output: output.join().unwrap_or_default(),
        errors: errors.join().unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(code: i32, output: &str, errors: &str) -> Answer {
        Answer {
            code: Some(code),
            output: output.into(),
            errors: errors.into(),
        }
    }

    fn names() -> Vec<String> {
        ["a", "b", "c", "d"].map(str::to_owned).to_vec()
    }

    #[test]
    fn each_branch_says_where_it_is() {
        let json = r#"{"data":{"repository":{"id":"R",
            "r0":{"id":"1"},"p0":{"nodes":[
                {"number":9,"state":"OPEN","isDraft":false,"isCrossRepository":true},
                {"number":7,"state":"OPEN","isDraft":true,"isCrossRepository":false},
                {"number":3,"state":"CLOSED","isDraft":false,"isCrossRepository":false}]},
            "r1":null,"p1":{"nodes":[
                {"number":4,"state":"MERGED","isDraft":false,"isCrossRepository":false}]},
            "r2":{"id":"2"},"p2":{"nodes":[]},
            "r3":null,"p3":{"nodes":[]}}}}"#;
        let found = understand(&answer(0, json, ""), &names()).unwrap();
        let said = |name: &str| {
            let state = &found[name];
            let pull = state.pull_request.as_ref().map(|p| (p.number, p.state));
            (state.exists, pull)
        };
        assert_eq!(said("a"), (true, Some((7, PullState::Draft))));
        assert_eq!(said("b"), (false, Some((4, PullState::Merged))));
        assert_eq!(said("c"), (true, None));
        assert_eq!(said("d"), (false, None));
    }

    /// Les vraies réponses de `gh` 2.105.
    #[test]
    fn each_refusal_is_understood() {
        let missing = r#"{"data":{"repository":null},"errors":[{"type":"NOT_FOUND",
            "path":["repository"],"message":"Could not resolve to a Repository"}]}"#;
        for (answer, access) in [
            (
                answer(
                    4,
                    "",
                    "To get started with GitHub CLI, please run:  gh auth login",
                ),
                Access::SignedOut,
            ),
            (
                answer(
                    1,
                    r#"{"message":"Bad credentials","status":"401"}"#,
                    "gh: Bad credentials (HTTP 401)",
                ),
                Access::SignedOut,
            ),
            (
                answer(1, missing, "gh: Could not resolve to a Repository"),
                Access::Forbidden,
            ),
            (
                answer(
                    1,
                    "",
                    "gh: Resource protected by organization SAML enforcement. (HTTP 403)",
                ),
                Access::Forbidden,
            ),
            (
                answer(1, "", "error connecting to api.github.com"),
                Access::Unreachable,
            ),
            (answer(0, "<html>", ""), Access::Unreachable),
        ] {
            assert_eq!(understand(&answer, &names()), Err(access));
        }
    }

    #[test]
    fn names_never_enter_the_query() {
        let query = query(2);
        assert!(query.contains("$b1:String!") && query.contains("r1:ref(qualifiedName:$b1)"));
        assert_eq!(query.matches('{').count(), query.matches('}').count());
    }

    #[test]
    fn a_program_that_hangs_is_stopped() {
        let mut command = if cfg!(windows) {
            let mut command = Command::new("ping");
            command.args(["-n", "30", "127.0.0.1"]);
            command
        } else {
            let mut command = Command::new("sleep");
            command.arg("30");
            command
        };
        command.stdin(Stdio::null());
        let start = Instant::now();
        let error = output(command, Duration::from_millis(200)).err().unwrap();
        assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
        assert!(start.elapsed() < Duration::from_secs(10));
        let error = output(Command::new("nul-programme-de-ce-nom"), TIMEOUT).err();
        assert_eq!(error.unwrap().kind(), std::io::ErrorKind::NotFound);
    }

    /// Avec le vrai `gh` de ce poste et son compte : `cargo test -p trackstorm-git -- --ignored`.
    #[test]
    #[ignore = "demande gh, un compte et le réseau"]
    fn github_answers_for_real() {
        let names = ["main", "nulle-part"].map(str::to_owned);
        let found = branches("https://github.com/Gretsok/TrackStorm", &names).unwrap();
        assert!(found["main"].exists && !found["nulle-part"].exists);
        let hidden = branches("https://github.com/Gretsok/nulle-part-du-tout", &names);
        assert_eq!(hidden, Err(Access::Forbidden));
    }
}
