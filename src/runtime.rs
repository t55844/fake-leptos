// ── THE PROBLEM ───────────────────────────────────────────────────────────────
// We have components and JSX. But every render is a one-shot call — nothing
// updates when data changes. For a reactive UI we need:
//
//   let count = Signal::new(0);                  // a value that can change
//   Effect::new(|| println!("{}", count.get())); // re-runs when count changes
//   count.set(1);                                // triggers the effect automatically
//
// The question is: how does `count` know that the Effect depends on it?
// Nobody explicitly registered the dependency. Yet somehow, when count.set()
// is called, the effect re-runs. This is the runtime's job.
//
// ── THE CORE INSIGHT: CURRENT OBSERVER ───────────────────────────────────────
// The runtime maintains a thread-local slot: "which effect is running right now?"
//
//   CURRENT_OBSERVER: Option<Effect>   ← globally accessible, one per thread
//
// When an Effect runs:
//   1. runtime sets CURRENT_OBSERVER = Some(this_effect)
//   2. the effect's closure executes (and may call signal.get())
//   3. runtime clears CURRENT_OBSERVER = None
//
// When Signal::get() is called:
//   1. check CURRENT_OBSERVER
//   2. if Some(effect) → add that effect to this signal's subscriber list
//   3. return the value
//
// When Signal::set() is called:
//   1. store the new value
//   2. for each subscriber in the list → re-run it
//
// Result: the dependency graph builds itself as a side-effect of reads.
// This is called "automatic dependency tracking" or "fine-grained reactivity".
// SolidJS, MobX, Vue's reactivity system, and Leptos all use this pattern.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

// ── WHY Rc<RefCell<T>> ────────────────────────────────────────────────────────
// Your first attempt stored SignalInner directly inside Signal. Two problems:
//
//   Problem A — mutation through &self:
//     get(&self) needs to push a subscriber → that's mutation.
//     Rust won't allow mutation through a shared reference.
//     RefCell fixes this: it moves the borrow check to runtime.
//     .borrow()     → shared read   (panics if a mut borrow is active)
//     .borrow_mut() → exclusive write (panics if any borrow is active)
//     So get(&self) can call .borrow_mut() to push a subscriber — no &mut needed.
//
//   Problem B — shared ownership:
//     If Signal owns its inner data, you can only have one copy.
//     But in a real program, many closures need to hold the same signal.
//     Rc (reference-counted pointer) lets N handles point to one allocation.
//     Rc::clone() is cheap — it just increments the counter.
//     When the last Rc drops, the data is freed.
//
// Together: Rc<RefCell<T>> = "many owners, any can mutate, single-threaded safe".
// This is the standard pattern in Rust for shared mutable state on one thread.

// ── WHY Weak IN SUBSCRIBERS ───────────────────────────────────────────────────
// If Signal held Rc<EffectInner>, it would keep effects alive forever.
// The user might drop their Effect handle, but Signal still has a strong Rc —
// the effect never frees. That's a memory leak (Rc cycle).
//
// Weak<T> is a non-owning pointer. It doesn't prevent the data from being freed.
// .upgrade() → Option<Rc<T>>: returns Some if still alive, None if already dropped.
// So: store Weak in subscribers; upgrade before running; silently skip dead effects.

// ── STEP 1: CURRENT_OBSERVER ─────────────────────────────────────────────────
// thread_local! declares a variable that each thread gets its own copy of.
// Access is always through .with(|slot| ...) — you never get a direct reference.
// We store Weak (not Rc) so the slot doesn't accidentally keep effects alive.

thread_local! {
    static CURRENT_OBSERVER: RefCell<Option<Weak<EffectInner>>> = RefCell::new(None);
}

// ── STEP 2: Effect ────────────────────────────────────────────────────────────
// EffectInner holds the closure. Effect is a public handle (just wraps an Rc).
// Having the Rc-vs-Inner split lets us:
//   - Store Weak<EffectInner> in signal subscriber lists (avoids Rc cycle)
//   - Clone the Effect handle cheaply (Rc::clone, not closure clone)

struct EffectInner {
    f: Box<dyn Fn()>,
}

#[derive(Clone)]
pub struct Effect(Rc<EffectInner>);

impl Effect {
    pub fn new(f: impl Fn() + 'static) -> Self {
        // 'static means the closure can't borrow from the local stack —
        // it must own its captures or reference 'static data.
        // This is required because the effect outlives the call to new().
        let inner = Rc::new(EffectInner { f: Box::new(f) });
        let effect = Effect(inner);
        effect.run(); // run once immediately to collect initial dependencies
        effect
    }

    fn run(&self) {
        // Announce "I am the current observer" before calling the closure.
        // Any signal.get() that runs inside the closure will see this and register.
        CURRENT_OBSERVER.with(|obs| {
            // Rc::downgrade turns Rc → Weak (no ownership, no refcount increase)
            *obs.borrow_mut() = Some(Rc::downgrade(&self.0));
        });

        (self.0.f)(); // run the closure — this is where subscriptions are registered

        // Clear the observer slot so signals outside this effect don't subscribe.
        CURRENT_OBSERVER.with(|obs| {
            *obs.borrow_mut() = None;
        });
    }
}

// ── STEP 3: Signal<T> ─────────────────────────────────────────────────────────

struct SignalInner<T> {
    value: T,
    subscribers: Vec<Weak<EffectInner>>, // Weak so dead effects get silently skipped
}

#[derive(Clone)]
pub struct Signal<T>(Rc<RefCell<SignalInner<T>>>);

impl<T: Clone> Signal<T> {
    pub fn new(initial: T) -> Self {
        Signal(Rc::new(RefCell::new(SignalInner {
            value: initial,
            subscribers: Vec::new(),
        })))
    }

    pub fn get(&self) -> T {
        // If an effect is currently running, register it as a subscriber.
        CURRENT_OBSERVER.with(|obs| {
            if let Some(weak_effect) = obs.borrow().as_ref() {
                let mut inner = self.0.borrow_mut();
                // Deduplicate: each effect should appear at most once per signal.
                // Without this, every re-run of the effect pushes another entry,
                // so `set()` fires the effect N times after N re-runs.
                // Weak::as_ptr() gives the raw allocation address without upgrading.
                let ptr = weak_effect.as_ptr();
                let already = inner.subscribers.iter().any(|w| w.as_ptr() == ptr);
                if !already {
                    inner.subscribers.push(weak_effect.clone());
                }
            }
        });
        self.0.borrow().value.clone() //// why self.0?
    }

    pub fn set(&self, new_value: T) {
        // Note: &self not &mut self — RefCell provides the mutation.
        // Your attempt used `mut self` which MOVES (and destroys) the signal.
        self.0.borrow_mut().value = new_value; //// why self.0?

        // Collect live effects BEFORE running them.
        // If we held the borrow while running, an effect that calls signal.get()
        // would try to borrow again → runtime panic (double borrow).
        let live: Vec<Rc<EffectInner>> = self.0.borrow() //// why self.0 and a Vec of Rc of EffectInner?
            .subscribers.iter()
            .filter_map(|w| w.upgrade()) // upgrade Weak → Option<Rc>; None = dead effect //// what is the difference between Weak and Option<Rc>?
            .collect();

        for inner in live { //// live means that the effect was weak then got upgraded?
            Effect(inner).run();
        }
    }
}

// ── DEMO ──────────────────────────────────────────────────────────────────────
// Uncomment in main.rs with: use crate::runtime::{Signal, Effect};
//
//   let count = Signal::new(0);
//   let c = count.clone();
//   let _e = Effect::new(move || println!("count = {}", c.get()));
//   // prints "count = 0" immediately (first run collects the dependency)
//   count.set(1);   // prints "count = 1"
//   count.set(2);   // prints "count = 2"
//
// ── WHAT LEPTOS ACTUALLY DOES ─────────────────────────────────────────────────
// Real Leptos uses a centralized Runtime struct — a slab (arena) of nodes indexed
// by NodeId (a usize). Signals and Effects don't hold Rc pointers to each other;
// they hold integer IDs and look up state in the Runtime.
//
// This solves the Rc cycle problem cleanly, and lets the runtime do things like:
//   - batch multiple signal updates before running effects
//   - track "scope" lifetimes (drop all signals/effects when a component unmounts)
//   - support async effects and resources
//
// For our fake version, Rc<RefCell<...>> with Weak back-pointers is enough to
// demonstrate the concept without the arena machinery.
