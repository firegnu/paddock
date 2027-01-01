//! `paddock ctl swarm`: a controller hands over a swarm it has set up, for the user to look over,
//! and asks what became of it (DESIGN §13 P5-277). There is no operation to start one.
use super::*;
use crate::swarm_suggest::Asked;

/// How long it is waited for what is wrong with a suggestion: ranch is asked who can take part.
const CHECKING: Duration = Duration::from_secs(25);

pub(super) fn parse(args: &[String], caller: Caller) -> Result<Message> {
    let (verb, args) = args.split_first().context("missing swarm command")?;
    let allowed: &[&str] = match verb.as_str() {
        "suggest" => &["--file", "--instance", "--request-id"],
        "suggestion" => &["--instance"],
        _ => bail!("unknown swarm command; use paddock ctl --help"),
    };
    let mut values = std::collections::BTreeMap::new();
    let mut id = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if verb == "suggestion" && !arg.starts_with('-') && id.is_none() {
            id = Some(arg.clone());
            continue;
        }
        anyhow::ensure!(allowed.contains(&arg.as_str()), "unexpected argument {arg}");
        let value = args.next().context("option needs a value")?.clone();
        anyhow::ensure!(
            values.insert(arg.as_str(), value).is_none(),
            "duplicate option {arg}"
        );
    }
    let instance = values.remove("--instance");
    if let Some(id) = &instance {
        socket_path(std::path::Path::new("/"), id)?;
    }
    let (operation, request_id) = if verb == "suggestion" {
        let id = id.context("suggestion needs its ID")?;
        (Operation::Suggestion { id }, None)
    } else {
        let file = values.remove("--file");
        let text = task::body(file.context("swarm suggest needs --file PATH or --file -")?)?;
        let mut suggestion: Asked = serde_json::from_str(&text)?;
        if let Some(cwd) = &mut suggestion.cwd {
            let path = cli::expand_home(cwd)?.canonicalize();
            let path = path.with_context(|| format!("cwd is not a folder that is there: {cwd}"))?;
            *cwd = path.to_string_lossy().into_owned();
        }
        let id = values.remove("--request-id");
        anyhow::ensure!(
            id.as_ref()
                .is_none_or(|id| !id.is_empty() && id.len() <= 128),
            "request_id must contain 1–128 bytes"
        );
        let id = id.map_or_else(random_id, Ok)?;
        (Operation::Suggest { suggestion }, Some(id))
    };
    Ok(Message {
        instance: instance.unwrap_or_default(),
        request_id,
        caller,
        operation,
    })
}

/// What came of the suggestion `message`, whose first answer was `value`: that is looked into
/// without holding up the window.
pub(super) fn settled(message: &Message, mut value: Value) -> Value {
    let Some(request) = &message.request_id else {
        return value;
    };
    let poll = Message {
        request_id: None,
        operation: Operation::Request {
            request: request.clone(),
        },
        ..message.clone()
    };
    let deadline = Instant::now() + CHECKING;
    while matches!(value["state"].as_str(), Some("checking" | "uncertain"))
        && Instant::now() < deadline
    {
        thread::sleep(Duration::from_millis(50));
        match exchange(&poll) {
            Ok(next) if next["error"]["code"] != "request_unavailable" => value = next,
            _ => {}
        }
    }
    value
}
