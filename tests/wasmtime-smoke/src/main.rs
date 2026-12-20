//! wasmtime and memmap2 smoke test for native AROS, with the engine settings
//! Zed uses there. Every check prints PASS or FAIL; the exit code is 0 only
//! when all pass. A hang in the "fiber preemption" step means the scheduler
//! saw a fiber stack outside the task's stack bounds.
use std::{
    future::Future,
    io::Write as _,
    pin::{Pin, pin},
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};
use wasmtime::*;

static WASM: &[u8] = include_bytes!("smoke.wasm");

fn block_on<F: Future>(f: F) -> (F::Output, usize) {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    let mut polls = 0;
    loop {
        polls += 1;
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return (v, polls);
        }
        std::thread::yield_now();
    }
}

struct YieldOnce(bool);
impl Future for YieldOnce {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
        if self.0 {
            Poll::Ready(())
        } else {
            self.0 = true;
            Poll::Pending
        }
    }
}

fn check(all: &mut bool, name: &str, ok: bool, detail: impl std::fmt::Display) {
    println!("{} {name}: {detail}", if ok { "PASS" } else { "FAIL" });
    let _ = std::io::stdout().flush();
    *all &= ok;
}

fn main() -> ExitCode {
    let mut all = true;
    let mut config = Config::new();
    config.wasm_component_model(true);
    config.epoch_interruption(true);
    config.signals_based_traps(false);
    config.memory_reservation(64 << 20);
    config.memory_reservation_for_growth(16 << 20);
    let t = Instant::now();
    let engine = match Engine::new(&config) {
        Ok(e) => e,
        Err(e) => {
            check(&mut all, "engine", false, format!("{e:?}"));
            return ExitCode::FAILURE;
        }
    };
    check(&mut all, "engine", true, "created");

    let module = match Module::new(&engine, WASM) {
        Ok(m) => m,
        Err(e) => {
            check(&mut all, "compile (cranelift, RW->RX)", false, format!("{e:?}"));
            return ExitCode::FAILURE;
        }
    };
    check(&mut all, "compile (cranelift, RW->RX)", true, format!("{:?}", t.elapsed()));

    let stop = Arc::new(AtomicBool::new(false));
    let ticker = {
        let engine = engine.weak();
        let stop = stop.clone();
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(10));
                match engine.upgrade() {
                    Some(e) => e.increment_epoch(),
                    None => break,
                }
            }
        })
    };

    let mut linker: Linker<()> = Linker::new(&engine);
    linker
        .func_wrap_async("host", "yield", |_caller: Caller<'_, ()>, (): ()| {
            Box::new(YieldOnce(false))
        })
        .unwrap();
    let mut store = Store::new(&engine, ());
    store.set_epoch_deadline(1_000_000);
    let (instance, _) = block_on(linker.instantiate_async(&mut store, &module));
    let instance = match instance {
        Ok(i) => i,
        Err(e) => {
            check(&mut all, "instantiate", false, format!("{e:?}"));
            return ExitCode::FAILURE;
        }
    };
    check(&mut all, "instantiate", true, "async");

    let run = instance.get_typed_func::<i32, i32>(&mut store, "run").unwrap();
    let (r, polls) = block_on(run.call_async(&mut store, 41));
    check(
        &mut all,
        "async host call (fiber suspend/resume)",
        matches!(r, Ok(42)) && polls >= 2,
        format!("{r:?} after {polls} polls"),
    );

    let grow = instance.get_typed_func::<i32, i32>(&mut store, "grow").unwrap();
    let (r1, _) = block_on(grow.call_async(&mut store, 2));
    let (r2, _) = block_on(grow.call_async(&mut store, 5));
    let mem = instance.get_memory(&mut store, "mem").unwrap();
    check(
        &mut all,
        "memory.grow",
        matches!(r1, Ok(1)) && matches!(r2, Ok(-1)) && mem.size(&store) == 3,
        format!("{r1:?} then {r2:?} beyond max, {} pages", mem.size(&store)),
    );
    mem.data_mut(&mut store)[0x20000..0x20004].copy_from_slice(&0x1234_5678u32.to_le_bytes());

    let load = instance.get_typed_func::<i32, i32>(&mut store, "load").unwrap();
    let (r, _) = block_on(load.call_async(&mut store, 0x20000));
    check(&mut all, "load in bounds", matches!(r, Ok(0x1234_5678)), format!("{r:x?}"));
    let (r, _) = block_on(load.call_async(&mut store, 0x30000 - 2));
    let trap = r.as_ref().err().and_then(|e| e.downcast_ref::<Trap>()).copied();
    check(
        &mut all,
        "out-of-bounds trap (no signals)",
        trap == Some(Trap::MemoryOutOfBounds),
        format!("{r:?}"),
    );
    let (r, _) = block_on(run.call_async(&mut store, 1));
    check(&mut all, "store usable after trap", matches!(r, Ok(2)), format!("{r:?}"));

    let yields = Arc::new(AtomicU32::new(0));
    {
        let yields = yields.clone();
        store.epoch_deadline_callback(move |_| {
            if yields.fetch_add(1, Ordering::Relaxed) < 30 {
                Ok(UpdateDeadline::Yield(1))
            } else {
                Ok(UpdateDeadline::Interrupt)
            }
        });
    }
    store.set_epoch_deadline(1);
    let spin = instance.get_typed_func::<(), ()>(&mut store, "spin").unwrap();
    let t = Instant::now();
    let (r, polls) = block_on(spin.call_async(&mut store, ()));
    let trap = r.as_ref().err().and_then(|e| e.downcast_ref::<Trap>()).copied();
    check(
        &mut all,
        "fiber preemption: epoch yields, then interrupt",
        trap == Some(Trap::Interrupt) && polls > 30,
        format!("{} yields, {polls} polls, {:?}", yields.load(Ordering::Relaxed), t.elapsed()),
    );
    stop.store(true, Ordering::Relaxed);
    let _ = ticker.join();

    // tree-sitter's wasm store (wasmtime's C API) on an engine configured as
    // Zed's language crate configures it on AROS.
    let mut ts_config = Config::new();
    ts_config.memory_reservation(64 << 20);
    ts_config.memory_reservation_for_growth(16 << 20);
    let r = Engine::new(&ts_config).map_err(|e| format!("{e:?}")).and_then(|engine| {
        let store = tree_sitter::WasmStore::new(&engine).map_err(|e| format!("{e:?}"))?;
        let mut parser = tree_sitter::Parser::new();
        parser.set_wasm_store(store).map_err(|e| format!("{e:?}"))?;
        let mut store = parser.take_wasm_store().unwrap();
        let bad = store.load_language("none", b"not wasm");
        Ok(bad.is_err())
    });
    check(&mut all, "tree-sitter wasm store", matches!(r, Ok(true)), format!("{r:?}"));

    // memmap2: read-only file map (MAP_PRIVATE on AROS), anonymous map.
    let path = std::env::temp_dir().join("wsmoke-map.bin");
    let data: Vec<u8> = (0..20_000u32).map(|i| (i * 7) as u8).collect();
    let r = std::fs::write(&path, &data).and_then(|()| {
        let file = std::fs::File::open(&path)?;
        let map = unsafe { memmap2::Mmap::map(&file)? };
        Ok(map[..] == data[..])
    });
    check(&mut all, "memmap2 read-only file map", matches!(r, Ok(true)), format!("{r:?} ({})", path.display()));
    let r = memmap2::MmapMut::map_anon(1 << 20).map(|mut m| {
        m[12345] = 99;
        m[12345] == 99 && m[0] == 0
    });
    check(&mut all, "memmap2 anonymous map", matches!(r, Ok(true)), format!("{r:?}"));
    let r = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .and_then(|f| unsafe { memmap2::MmapMut::map_mut(&f) });
    println!("INFO memmap2 shared writable map: {:?} (ENOTSUP expected on AROS)", r.map(|m| m.len()));
    let _ = std::fs::remove_file(&path);

    println!("{}", if all { "WSMOKE_PASS" } else { "WSMOKE_FAIL" });
    if all { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
