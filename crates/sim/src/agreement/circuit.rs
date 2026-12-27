//! The generated SystemVerilog compared with the meaning of its model:
//! Yosys reads the design as it reads it to synthesise it, and writes one
//! clock cycle as a formula over the registers before and after.
//!
//! Every register may hold any bits before the cycle; the claim is about
//! those that stand for an object the model allows. The assertions of the
//! design are left out: what is proved here owes them nothing.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use qed_cartridge_api::bounded::Kind;
use qed_cartridge_api::rust::snake;
use qed_cartridge_api::targets;

use super::{
    Ask, Claim, Limits, Outcome, Place, Report, Story, ask_solver, decide, parallel, pieces,
    written,
};
use crate::meaning::{Meaning, all, any};
use crate::process::run_within;

/// The names every module declares besides its registers.
const KEPT: [&str; 6] = ["clk", "rst", "ev", "status", "accepted", "rules_ok"];

const READ_LIMIT: Duration = Duration::from_secs(300);

/// A port of a module, as Yosys says it is.
#[derive(Debug, Clone, Copy)]
struct Port {
    width: usize,
    signed: bool,
}

/// A module read by Yosys.
struct Design {
    module: String,
    /// The formula of one cycle.
    formula: String,
    ports: BTreeMap<String, Port>,
    /// The bits of each named constant of the package.
    codes: BTreeMap<String, u64>,
}

pub fn agree(m: &Meaning<'_>, dir: &Path, limits: &Limits) -> Result<Report, String> {
    let work = super::work_folder("agree-sv", &m.class.class.name)?;
    let design = Design::read(m, dir, &work);
    let _ = std::fs::remove_dir_all(&work);
    let design = design?;
    let questions = questions(m, &design)?;
    let class = &m.class.class.name;
    let asks: Vec<Ask<'_>> = questions
        .iter()
        .map(|q| Ask {
            what: q.what.clone(),
            script: Ok(q.script(&design, &format!("(not {})", q.same))),
            story: &q.story,
            gives: &q.gives,
        })
        .collect();
    let mut claims = decide(class, "SystemVerilog", &asks, limits);
    claims.push(design.distinct(m));
    let mut covers = Vec::new();
    for q in &questions {
        covers.extend(q.story.taken.iter().map(|(id, taken)| (q, id, taken)));
    }
    let transitions = covers.len();
    let mut reached = 0;
    if limits.covers {
        let found = parallel(limits.jobs, &covers, |(q, id, taken)| {
            let a = ask_solver(
                &format!("{class} SystemVerilog reaches {id}"),
                &q.script(&design, taken),
                &[],
                limits,
            );
            (id.to_string(), a.said)
        });
        for (id, said) in found {
            let why = match said {
                Ok(true) => {
                    reached += 1;
                    continue;
                }
                Ok(false) => {
                    "no cycle of the circuit takes this transition: the proof says nothing of it"
                        .into()
                }
                Err(why) => why,
            };
            claims.push(Claim {
                what: id,
                outcome: Outcome::Unknown(why),
                work: 0,
                memory: 0.0,
            });
        }
    }
    Ok(Report {
        class: m.class.class.name.clone(),
        target: "SystemVerilog",
        claims,
        reached,
        transitions,
    })
}

/// One thing asked of a cycle of the circuit.
struct Question {
    what: String,
    story: Story,
    /// What is known of the registers and inputs before the cycle.
    given: Vec<String>,
    /// The outputs the circuit gives, by label.
    gives: Vec<String>,
    /// Whether they are what the model says.
    same: String,
}

impl Question {
    fn script(&self, design: &Design, ask: &str) -> String {
        let m = &design.module;
        format!(
            "(set-logic QF_BV)\n{}{}\n(declare-const now |{m}_s|)\n(declare-const next |{m}_s|)\n\
             (assert (|{m}_t| now next))\n(assert (|{m}_h| now))\n(assert (|{m}_h| next))\n\
             (assert {})\n(assert {})\n(assert {ask})\n(check-sat)\n",
            design.formula,
            self.story.text,
            all(&self.given),
            self.story.allowed,
        )
    }
}

fn questions(m: &Meaning<'_>, d: &Design) -> Result<Vec<Question>, String> {
    let mut out = Vec::new();
    let (before, after) = (d.object(m, "now")?, d.object(m, "next")?);
    let answers: Vec<String> = super::answer_names(targets::systemverilog())
        .iter()
        .map(|a| format!("{}_{a}", upper(&m.model.name)))
        .collect();
    let status = d.numbered("status", "next", &answers)?;
    let reset = d.truth("rst", "now")?;
    let running = format!("(not {reset})");
    // A question about the registers after a cycle.
    let step = |what: String, story: Story, mut given: Vec<String>, inputs: &[String]| {
        given.extend(equal(story.inputs.iter().map(|i| i.name.as_str()), inputs));
        let mut code = vec![status.clone()];
        code.extend(after.clone());
        given.extend(equal(story.outputs.iter().map(|o| o.name.as_str()), &code));
        Question {
            what,
            gives: story.outputs.iter().map(|o| o.label.clone()).collect(),
            same: story.same.clone(),
            given,
            story,
        }
    };
    // Whatever the registers and the inputs were.
    let story = Story::reset(m)?;
    out.push(step("reset".into(), story, vec![reset.clone()], &[]));

    let class = upper(&m.class.class.name);
    let ev = d.number("ev", "now")?;
    let mut events = Vec::new();
    for event in &m.class.events {
        let code = d.code(&format!("{class}_EV_{}", upper(&event.name)))?;
        events.push(format!("(= {ev} (_ bv{code} 64))"));
    }
    for (e, event) in m.class.events.iter().enumerate() {
        let story = Story::event(m, e)?;
        let mut inputs = before.clone();
        let procedure = m.procedure(e).ok_or("an event without a procedure")?;
        for (i, k) in event.kinds.iter().enumerate() {
            let p = &event.params[i];
            // A parameter that nothing reads has no port: any value.
            let read = procedure
                .arguments
                .iter()
                .any(|a| a.name == p.name && a.read);
            inputs.push(if read {
                d.given(m, &format!("{}_{}", snake(&event.name), snake(&p.name)), k)?
            } else {
                story.inputs[story.of_object + i].name.clone()
            });
        }
        let given = vec![running.clone(), events[e].clone()];
        out.push(step(event.name.clone(), story, given, &inputs));
    }

    // A cycle without an event, whatever `ev` holds then: every register
    // stays, the status too.
    let (mut s, object, allowed) = Story::started(m)?;
    s.note("no event");
    let zero = s.numbers.wide(0);
    let mut story = Story::finished(
        m,
        s,
        Some(&object),
        &[],
        allowed,
        &zero,
        &object.fields,
        Vec::new(),
    );
    let (then, kept) = (d.number("status", "now")?, d.number("status", "next")?);
    story.same = format!(
        "(and (= {then} {kept}) {})",
        story
            .same
            .replacen(&format!("(= {zero} code.answer)"), "true", 1)
    );
    let given = vec![running.clone(), format!("(not {})", any(&events))];
    let mut idle = step("no event".into(), story, given, &before);
    idle.gives.retain(|g| g != "answer");
    out.push(idle);

    // A query is read in the same cycle, from the registers and its inputs.
    for (k, q) in m.queries() {
        let story = Story::query(m, k, q)?;
        let name = snake(&q.name);
        let port = written(targets::systemverilog(), &KEPT, &q.name);
        let mut inputs = before.clone();
        for p in &q.params {
            let kind = super::kind_of(&p.r#type);
            inputs.push(d.given(m, &format!("{name}_{}", snake(&p.name)), &kind)?);
        }
        let mut given = equal(story.inputs.iter().map(|i| i.name.as_str()), &inputs);
        let bits = story
            .outputs
            .iter()
            .filter(|o| o.label.starts_with("selected["));
        let bits: Vec<_> = bits.cloned().collect();
        if d.port(&port)?.width != bits.len() {
            return Err(format!("the port {port} has not one bit a position"));
        }
        let mut gives = Vec::new();
        for (i, b) in bits.iter().enumerate() {
            let bit = d.bit(&port, i, "now")?;
            given.push(format!("(= {} (ite {bit} (_ bv1 64) (_ bv0 64)))", b.name));
            gives.push(b.label.clone());
        }
        // Without a parameter that has a range, nothing can be outside it.
        let outside = format!("{port}_out_of_range");
        if d.ports.contains_key(&outside) {
            let outside = d.truth(&outside, "now")?;
            let answer = format!(
                "(ite {outside} (_ bv{} 64) (_ bv{} 64))",
                crate::meaning::OUT_OF_RANGE,
                crate::meaning::OK
            );
            given.push(format!("(= code.answer {answer})"));
        } else {
            given.push(format!("(= code.answer (_ bv{} 64))", crate::meaning::OK));
        }
        gives.push("answer".into());
        let same = story.as_expected(|label| gives.iter().any(|g| g == label));
        out.push(Question {
            what: format!("query {}", q.name),
            story,
            given,
            gives,
            same,
        });
    }
    Ok(out)
}

/// Each constant equal to its term.
fn equal<'a>(constants: impl Iterator<Item = &'a str>, terms: &[String]) -> Vec<String> {
    let pairs = constants.zip(terms);
    pairs.map(|(c, t)| format!("(= {c} {t})")).collect()
}

fn upper(name: &str) -> String {
    snake(name).to_ascii_uppercase()
}

impl Design {
    fn read(m: &Meaning<'_>, dir: &Path, work: &Path) -> Result<Design, String> {
        let target = targets::systemverilog();
        let module = written(target, &[], &m.class.class.name);
        let package = format!("{}_pkg", snake(&m.model.name));
        let mut files = vec![dir.join(format!("{package}.sv"))];
        files.push(dir.join(format!("{}.sv", snake(&m.class.class.name))));
        let names = constants(m).concat();
        let codes = work.join("codes.sv");
        std::fs::write(&codes, codes_module(&package, &names)).map_err(|e| e.to_string())?;
        let (formula, about) = (work.join("design.smt2"), work.join("design.json"));
        yosys(
            &files,
            &format!(
                "prep -top {module}; async2sync; dffunmap; write_smt2 -stbv -wires {}; write_json {}",
                formula.display(),
                about.display()
            ),
        )?;
        let coded = work.join("codes.json");
        yosys(
            &[files[0].clone(), codes],
            &format!("prep -top agree_codes; write_json {}", coded.display()),
        )?;
        let read =
            |p: &Path| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
        let bits = port_bits(&read(&coded)?, "agree_codes")?;
        let mut codes = BTreeMap::new();
        for (i, name) in names.iter().enumerate() {
            let (_, bits) = bits
                .get(&format!("c{i}"))
                .ok_or("a constant without bits")?;
            let mut code = 0u64;
            for (k, b) in bits.iter().enumerate() {
                match b.as_str() {
                    "0" => {}
                    "1" => code |= 1 << k,
                    _ => return Err(format!("{name} is no constant")),
                }
            }
            codes.insert(name.clone(), code);
        }
        let ports = port_bits(&read(&about)?, &module)?;
        let ports = ports.into_iter().map(|(name, (signed, bits))| {
            let width = bits.len();
            (name, Port { width, signed })
        });
        Ok(Design {
            formula: read(&formula)?,
            ports: ports.collect(),
            codes,
            module,
        })
    }

    /// That no two constants of an enumeration have one code.
    fn distinct(&self, m: &Meaning<'_>) -> Claim {
        let mut same = Vec::new();
        for group in constants(m) {
            for (i, a) in group.iter().enumerate() {
                let others = group[i + 1..].iter();
                let equal = others.filter(|b| self.codes.get(*b) == self.codes.get(a));
                same.extend(equal.map(|b| format!("{a} and {b} have one code")));
            }
        }
        Claim {
            what: "codes".into(),
            outcome: if same.is_empty() {
                Outcome::Proved
            } else {
                Outcome::Differs(same.join("\n"))
            },
            work: 0,
            memory: 0.0,
        }
    }

    fn port(&self, name: &str) -> Result<Port, String> {
        let p = self.ports.get(name).copied();
        p.ok_or_else(|| format!("the module {} has no port {name}", self.module))
    }

    fn code(&self, constant: &str) -> Result<u64, String> {
        let c = self.codes.get(constant).copied();
        c.ok_or_else(|| format!("no constant {constant}"))
    }

    /// A port of one bit.
    fn truth(&self, name: &str, state: &str) -> Result<String, String> {
        match self.port(name)?.width {
            1 => Ok(format!("(|{}_n {name}| {state})", self.module)),
            w => Err(format!("the port {name} has {w} bits, not one")),
        }
    }

    fn bit(&self, name: &str, i: usize, state: &str) -> Result<String, String> {
        if self.port(name)?.width == 1 {
            return self.truth(name, state);
        }
        Ok(format!(
            "(= ((_ extract {i} {i}) (|{}_n {name}| {state})) #b1)",
            self.module
        ))
    }

    /// A port as a number, by its width and whether it is signed.
    fn number(&self, name: &str, state: &str) -> Result<String, String> {
        let p = self.port(name)?;
        let value = format!("(|{}_n {name}| {state})", self.module);
        Ok(match p.width {
            1 if p.signed => format!("(ite {value} (_ bv{} 64) (_ bv0 64))", u64::MAX),
            1 => format!("(ite {value} (_ bv1 64) (_ bv0 64))"),
            64 => value,
            w if w > 64 => return Err(format!("the port {name} has {w} bits")),
            w if p.signed => format!("((_ sign_extend {}) {value})", 64 - w),
            w => format!("((_ zero_extend {}) {value})", 64 - w),
        })
    }

    /// A port that holds one of the named constants, as its number in the
    /// model: -1 for anything else, the first where two have one code.
    fn numbered(&self, name: &str, state: &str, constants: &[String]) -> Result<String, String> {
        // Codes have no sign.
        let p = self.port(name)?;
        let bits = Design {
            ports: BTreeMap::from([(name.to_string(), Port { signed: false, ..p })]),
            module: self.module.clone(),
            formula: String::new(),
            codes: BTreeMap::new(),
        };
        let value = bits.number(name, state)?;
        let mut out = format!("(_ bv{} 64)", u64::MAX);
        for (i, c) in constants.iter().enumerate().rev() {
            let code = self.code(c)?;
            out = format!("(ite (= {value} (_ bv{code} 64)) (_ bv{i} 64) {out})");
        }
        Ok(out)
    }

    fn of_kind(
        &self,
        m: &Meaning<'_>,
        k: &Kind,
        name: &str,
        state: &str,
    ) -> Result<String, String> {
        match k {
            Kind::EnumKind { enumeration } => {
                let e = m.model.enums.iter().find(|e| e.id == *enumeration);
                let e = e.ok_or("no enumeration")?;
                self.numbered(name, state, &literals(e))
            }
            _ => self.number(name, state),
        }
    }

    /// An argument, from its input.
    fn given(&self, m: &Meaning<'_>, name: &str, k: &Kind) -> Result<String, String> {
        let port = written(targets::systemverilog(), &KEPT, name);
        self.of_kind(m, k, &port, "now")
    }

    /// The registers of an object as the numbers of the model, in its order.
    fn object(&self, m: &Meaning<'_>, state: &str) -> Result<Vec<String>, String> {
        let target = targets::systemverilog();
        let machine = m.class.machine.ok_or("no state machine")?;
        let each = pieces(m).into_iter().map(|(v, place)| {
            let Some(v) = v else {
                return self.numbered(&written(target, &KEPT, &machine.name), state, &states(m));
            };
            let name = written(target, &KEPT, &v.attr.name);
            match place {
                Place::One => self.of_kind(m, &v.kind, &name, state),
                Place::Count => self.number(&format!("{name}_count"), state),
                Place::At(i) => self.of_kind(m, &v.kind, &format!("{name}_{i}"), state),
            }
        });
        each.collect()
    }
}

fn literals(e: &qed_model::ir::Enum) -> Vec<String> {
    let start = upper(&e.name);
    let each = e.literals.iter();
    each.map(|l| format!("{start}_{}", upper(&l.name)))
        .collect()
}

fn states(m: &Meaning<'_>) -> Vec<String> {
    let Some(machine) = m.class.machine else {
        return Vec::new();
    };
    let start = format!("{}_{}", upper(&m.class.class.name), upper(&machine.name));
    let each = machine.states.iter();
    each.map(|s| format!("{start}_{}", upper(&s.name)))
        .collect()
}

/// Every named constant the questions need, by enumeration.
fn constants(m: &Meaning<'_>) -> Vec<Vec<String>> {
    let class = upper(&m.class.class.name);
    let answers = super::answer_names(targets::systemverilog());
    let answers = answers.iter();
    let answers = answers.map(|a| format!("{}_{a}", upper(&m.model.name)));
    let mut events = vec![format!("{class}_EV_NONE")];
    let named = m.class.events.iter();
    events.extend(named.map(|e| format!("{class}_EV_{}", upper(&e.name))));
    let mut out = vec![answers.collect(), states(m), events];
    out.extend(m.model.enums.iter().map(literals));
    out
}

/// A module whose outputs are the constants, for Yosys to say their bits.
fn codes_module(package: &str, names: &[String]) -> String {
    let ports: Vec<String> = (0..names.len())
        .map(|i| format!("    output logic [63:0] c{i}"))
        .collect();
    let values = names.iter().enumerate();
    let values = values.map(|(i, n)| format!("    assign c{i} = {package}::{n};\n"));
    format!(
        "module agree_codes (\n{}\n);\n{}endmodule\n",
        ports.join(",\n"),
        values.collect::<String>()
    )
}

fn yosys(files: &[PathBuf], then: &str) -> Result<(), String> {
    let files: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
    let script = format!("read_verilog -sv -DSYNTHESIS {}; {then}", files.join(" "));
    let mut c = Command::new(std::env::var("QED_YOSYS").unwrap_or_else(|_| "yosys".into()));
    c.args(["-q", "-p", &script]);
    let out = run_within(c, None, READ_LIMIT, "yosys")?;
    if out.status.success() {
        Ok(())
    } else {
        let why = String::from_utf8_lossy(&out.stderr).to_string();
        Err(format!("yosys: {}", why.trim()))
    }
}

/// The ports of a module in what `write_json` wrote: whether each is signed,
/// and its bits, a constant's written `0` or `1`.
fn port_bits(json: &str, module: &str) -> Result<BTreeMap<String, (bool, Vec<String>)>, String> {
    let doc: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let ports = doc["modules"][module]["ports"].as_object();
    let ports = ports.ok_or_else(|| format!("yosys has no module {module}"))?;
    let read = ports.iter().map(|(name, p)| {
        let bits = p["bits"].as_array().into_iter().flatten();
        let bits = bits.map(|b| match b {
            serde_json::Value::String(s) => s.clone(),
            other => format!("wire {other}"),
        });
        (name.clone(), (p["signed"] == 1, bits.collect()))
    });
    Ok(read.collect())
}
