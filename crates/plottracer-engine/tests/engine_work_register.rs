mod common;
use common::*;
use plottracer_engine::work_register::*;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[test]
fn matches_the_typescript() {
    replay("engine_work_register", 0.0, |c| match c.fn_name.as_str() {
        "scenario" => {
            let now = Rc::new(Cell::new(0.0f64));
            // (due, sequence) of each timer the register asked for, fired in due order as the clock advances
            let timers: Rc<RefCell<Vec<(f64, u64)>>> = Rc::new(RefCell::new(Vec::new()));
            let seq = Rc::new(Cell::new(0u64));
            let (n1, n2, t1, s1) = (now.clone(), now.clone(), timers.clone(), seq.clone());
            let mut reg = WorkRegister::new(
                Box::new(move || n1.get()),
                Box::new(move |ms| {
                    t1.borrow_mut().push((n2.get() + ms, s1.get()));
                    s1.set(s1.get() + 1);
                }),
            );
            let emits = Rc::new(Cell::new(0u64));
            let e1 = emits.clone();
            let sub = reg.subscribe(Box::new(move || e1.set(e1.get() + 1)));
            let mut handles: Vec<WorkId> = Vec::new();
            let mut out = Vec::new();
            for op in c.input[0].as_array().unwrap() {
                match op[0].as_str().unwrap() {
                    "start" => handles.push(reg.start(op[1].as_f64())),
                    "progress" => reg.progress(handles[op[1].as_u64().unwrap() as usize], num(&op[2])),
                    "end" => reg.end(handles[op[1].as_u64().unwrap() as usize]),
                    "advance" => {
                        let until = now.get() + num(&op[1]);
                        loop {
                            let next = {
                                let mut t = timers.borrow_mut();
                                t.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.1.cmp(&b.1)));
                                if t.first().is_some_and(|x| x.0 <= until) { Some(t.remove(0)) } else { None }
                            };
                            let Some((at, _)) = next else { break };
                            now.set(at);
                            reg.timer_fired();
                        }
                        now.set(until);
                    }
                    "unsubscribe" => reg.unsubscribe(sub),
                    _ => {}
                }
                let view = match reg.view() {
                    None => Value::Null,
                    Some(v) => json!({ "done": v.done.map(enc).unwrap_or(Value::Null), "total": v.total.map(enc).unwrap_or(Value::Null) }),
                };
                out.push(json!({ "now": enc(now.get()), "emits": emits.get(), "view": view }));
            }
            Some(Value::Array(out))
        }
        _ => None,
    });
}
