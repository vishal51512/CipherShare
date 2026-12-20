//! JSON boundary for Flutter. No secret material crosses this boundary.
use crate::{
    job::Job,
    network,
    profile::{Profile, fingerprint},
    transfer::Control,
};
use anyhow::{Result, bail, ensure};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex, atomic::Ordering};

static STATE: Mutex<Option<Arc<Control>>> = Mutex::new(None);
static STATUS: Mutex<Value> = Mutex::new(Value::Null);

fn status(value: Value) {
    *STATUS.lock().unwrap_or_else(|e| e.into_inner()) = value;
}

/// Execute a UI operation off the Dart UI thread.
pub fn request(input: String) -> String {
    match execute(&input) {
        Ok(v) => v,
        Err(e) => json!({"error":e.to_string()}),
    }
    .to_string()
}
fn execute(input: &str) -> Result<Value> {
    let data: Value = serde_json::from_str(input)?;
    let field = |name: &str| {
        data[name]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("missing {name}"))
    };
    let op = field("op")?;
    if op == "status" {
        return Ok(STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone());
    }
    if op == "discover" {
        return Ok(json!(
            tokio::runtime::Runtime::new()?.block_on(network::discover())?
        ));
    }
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if matches!(op, "pause" | "resume" | "cancel") {
        if let Some(c) = state.as_ref() {
            if op == "cancel" {
                c.cancelled.store(true, Ordering::Relaxed)
            } else {
                c.paused.store(op == "pause", Ordering::Relaxed)
            }
        }
        return Ok(Value::Null);
    }
    ensure!(state.is_none(), "a transfer is active");
    let p = Profile::open(None)?;
    match op {
        "pair" => p.pair(field("code")?, field("id")?)?,
        "forget" => {
            p.db.execute("DELETE FROM trust WHERE id=?", [field("id")?])?;
        }
        "clear" => {
            p.db.execute("DELETE FROM history", [])?;
        }
        "snapshot" => (),
        "start" => {
            let job: Job = serde_json::from_value(data["job"].clone())?;
            p.peer(&job.peer)?;
            let c = Arc::new(Control::default());
            *state = Some(c.clone());
            status(json!({"active":true}));
            if let Err(e) = std::thread::Builder::new().spawn(move || {
                let result = tokio::runtime::Runtime::new()
                    .map_err(anyhow::Error::from)
                    .and_then(|rt| {
                        rt.block_on(job.run(&p, &c, &|pos, size, speed| {
                            status(json!({"active":true,"pos":pos,"size":size,"speed":speed}))
                        }))
                    });
                let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
                *guard = None;
                status(match result {
                    Ok(bytes) => json!({"active":false,"bytes":bytes}),
                    Err(e) => json!({"active":false,"error":e.to_string()}),
                });
            }) {
                *state = None;
                return Err(e.into());
            }
            return Ok(Value::Null);
        }
        _ => bail!("unknown operation"),
    }
    let peers =
        p.db.prepare("SELECT id FROM trust ORDER BY rowid")?
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
    let history = p
        .db
        .prepare("SELECT time,peer,direction,bytes FROM history ORDER BY rowid DESC LIMIT 100")?
        .query_map([], |r| {
            Ok(json!({
                "time": r.get::<_,String>(0)?,
                "peer": r.get::<_,String>(1)?,
                "direction": r.get::<_,String>(2)?,
                "bytes": r.get::<_,i64>(3)?
            }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(
        json!({"id":fingerprint(&p.cert),"code":hex::encode(&p.cert),"peers":peers,"history":history}),
    )
}
