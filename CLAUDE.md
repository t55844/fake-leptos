# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Commands

```bash
cargo build          # compile
cargo run            # run main
cargo test           # run all tests
cargo test <name>    # run a single test by name
cargo check          # fast type-check without linking
cargo clippy         # lint
```

## Project Purpose

This is a learning-by-building project. The goal is to deeply understand [Leptos](https://leptos.dev/) (a Rust reactive UI framework) by re-implementing its core concepts from scratch — no external Leptos dependency. The pedagogical method is **need → solution**: first articulate the problem a concept solves, then implement a minimal version of it.

Concepts planned, in order:
1. `#[component]` — composable pieces of UI logic
2. The Leptos runtime — how components execute and are tracked
3. `#[server]` — server-side functions callable from the client
4. Reactive primitives: `Effect`, `Action`, `Resource`
5. `Suspense`, `Memo`, islands
6. `leptos-router`
7. Fine-grained reactivity and the reactive graph

## Approach

Each concept should be introduced with a comment block describing *the problem* first, then the code (or further comments) outlining the solution path. Prefer line-of-thought comments over finished, polished implementations — the value is understanding how Leptos arrives at its design, not building a production clone.

No external crates are used yet (`[dependencies]` is empty). Add only what is necessary to demonstrate a concept.
