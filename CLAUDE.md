<!-- mangen-coding-rules:v5 -->
### Coding Rules (MANGEN baseline, v5)
Mandatory for every code change in this project. Scale ceremony to project size (see note at end).

#### Readability & structure
1. DRY (strict). Every piece of knowledge lives in exactly one place. See a second copy → extract it to a shared function/service/module immediately. No copy-paste. Search for and reuse existing code before writing new. (DRY targets duplicated *knowledge*; code that merely looks similar but is semantically different is not grounds for premature abstraction — see rule 25.)
2. Single Responsibility (SRP). If you can't state a unit's purpose in one sentence without "and", split it.
3. Function/method ≤ ~50 lines (aim < 30); 50-80 is already a refactor warning; break long ones into named steps.
   HARD CEILING: a method/function MUST NEVER exceed 100 lines — split before then.
4. Keep LOC small by responsibility, not by hiding complexity; over the target, extract a module by responsibility.
   - Class / React component: target 100-300 LOC; 400-600 is a refactor warning; 700+ MUST be split.
   - File: target 200-500 LOC; prefer 300-500 for ordinary business logic. Over 500 requires a clear single responsibility and structure.
   - File hard signals: 700-1000 LOC is a refactor warning; 1000+ MUST be split before further feature work.
   - Task (one board card, one PR): about 2,000 changed LOC. Join small related work until a card has about that size; a smaller card is right only when the work stands alone. Above about 4,000, split into cards that do not wait for each other. A project may set another size.
   - Save the parts of a task as separate commits. Build and run its tests once, at the end, not after every part.
   - Large generated tables, config, or uniform handlers may exceed target only when the file has one responsibility and remains easy to scan.
   - LOC audits exclude standalone debug/log/diagnostic statements (`console.*`, `logger.*`, `log.*`, `addDiagnostic(...)`) and wrapped argument lines. Logging embedded in control flow, expressions, or behavior still counts.
   HARD CEILING: a file MUST NEVER exceed 1000 lines — split before then.
5. Nesting ≤ 3; prefer early return / guard clauses over if-ladders.
6. ≤ ~4 parameters; more → pass an object.
7. Intention-revealing names, no abbreviations. No dead or commented-out code.
8. Match the surrounding code's style; consistency over personal taste.

#### SOLID (SRP is rule 2)
9. OCP — extend via new implementations/strategies, not by editing working code.
10. LSP — a subtype is fully substitutable for its base: no surprises, no broken contracts.
11. ISP — many small, role-specific interfaces over one fat interface; clients don't depend on methods they don't use.
12. DIP — depend on abstractions; details depend on policy, not the reverse. The high-level module declares the interface (port); the low-level module implements it. Inject dependencies; never hard-code concrete implementations.

#### Clean Architecture (scale to project size)
13. Dependency rule — dependencies point inward, toward domain/policy. Inner layers know nothing of outer ones (DB, UI, frameworks, network).
14. Layers: Domain (entities, rules) ← Use cases ← Adapters (controllers, presenters, gateways) ← Infrastructure (DB, web, FS, external APIs). Outer layers are pluggable details.
15. Ports & Adapters — reach DB/network/FS only through an interface (port) declared inside; the adapter implementation lives outside.
16. Cross boundaries with plain DTOs, not ORM/framework objects; frameworks don't leak into the domain.
17. Business logic must be testable without UI/DB/network (follows from 13–16).
18. Organize by domain/feature, not only by technical layer — the structure should "scream" the domain.

#### Services & dependency injection
19. Put behavior into single-responsibility services (e.g. ExportService, SaveService). A service receives its collaborators via injection: ExportService takes a SaveService/Storage from outside, so the save strategy is swappable without touching the exporter.
20. Isolate side effects (I/O, network, FS) at the edges; keep the core pure and deterministic.

#### Clean Code
21. CQS — a function either changes state (command) or returns data (query), not both.
22. No flag parameters (a boolean that switches behavior) — split into two functions.
23. Law of Demeter — no `a.b.c.d` train wrecks; tell, don't ask.
24. null is not a normal path — use explicit types/Option/exceptions; fail fast on invariant violations.
25. Composition over inheritance; inherit only for a true "is-a" that honors LSP. KISS/YAGNI — don't over-engineer or build for an imagined future; one level of abstraction per function.
26. Minimize mutable state; prefer immutability and data locality.

#### Testability & errors
27. All functionality is covered by tests; a new feature/service ships with its tests. Test through the public interface, not internals.
28. Every bug fix ships with a regression test.
29. Never swallow errors silently — log or propagate. Intentional ignores require a comment explaining why.

> Scale layering and formalism to the task: full 4-layer Clean Architecture suits an application, not a 100-line script. The goal is managed dependencies and testability, not ceremony. Don't add ports/adapters where they're pure overhead.
<!-- /mangen-coding-rules:v5 -->

### Rust build and test cost

A change of `crates/` follows the rules listed in [docs/build-test-cpu.md](docs/build-test-cpu.md), and a claim about speed is backed by the meter named there.
