# Sintassi LampScript

LampScript viene suddiviso in vari file: `.las` per logica, `.lasml` per markup, `.lasd` per data (tipo SQL), `.lason` per object notation, e `.lbc` per il bytecode compilato (`LMP0`).

## Keywords

- `load std::las::println;` : importa moduli
- `fn main(&args: Vector<String>) -> Result<()>` : funzione, in questo caso `main` che ritorna un `Result`
- `let variablename: mod u8 = 0;` : dichiarazione variabile (`mod` modificabile; senza `mod` è immutabile per sicurezza senza Garbage Collector)
- `if x == 0 {} else if x == 1 {} else {}` : controlli condizionali
- `loop {}`, `break;`, `continue;`, `return ...;` : cicli e controllo di flusso
- `trait Nome {}` : traits
- `struct`, `enum`, `impl`, `object`
- `macro macro_name {}`
- `deco decorator_name {}`

## Tipi Base e Sicurezza (Zero-GC)

- Tipi primitivi: `u8`, `i32`, `i64`, `f64`, `usize`, `bool`, `String`, `null`.
- Tipi composti: `Vector<T>`, `Result<T>`, `core::las::Fn<>`, `Node` (handle diretto `u32` verso il DOM ad arena di Blanny Browser).
- **Nessun Garbage Collector**:
  - Le variabili dichiarate con `let x = ...;` sono immutabili.
  - Le variabili mutabili richiedono esplicitamente `let x: mod = ...;` (o `let mod x = ...;`).
  - Il codice JavaScript presente in pagine HTML (`<script>`) viene automaticamente transpilato in `.las` sicuro prima di essere compilato in bytecode `LMP0`.

## API DOM e Runtime Standard (`std::las` / `dom`)

- `std::las::println(valore);` : stampa un messaggio nella console del runtime.
- `dom.get("id")` : restituisce l'handle `Node` dell'elemento (oppure è possibile usare direttamente l'`@id` come handle, es. `text_one.text = "Clicked";`).
- `dom.create("tag")` : crea un nuovo elemento nel DOM.
- `parent.append(child)` : aggiunge un figlio al nodo.
- `node.text` / `node.text = "..."` : legge o aggiorna direttamente il testo del nodo.
- `node.set_attr("nome", "valore")` : imposta un attributo HTML.
- `node.set_style("proprieta", "valore")` : aggiorna uno stile CSS inline e forza il relayout.
- `node.on("click", () { ... })` / `node.on_click(() { ... })` : registra una callback su evento DOM.
- `std::las::Time.wait.from_millis(2000, () { ... });` : pianifica una callback asincrona non bloccante dopo N millisecondi.

## Transpilazione JS -> LAS (Automatica)

Per supportare le pagine web esistenti senza introdurre un Garbage Collector:
- `const x = v;` -> `let x = v;`
- `let x = v;` / `var x = v;` -> `let x: mod = v;`
- `function f(a) { ... }` -> `fn f(a) { ... }`
- `document.getElementById("id")` -> `dom.get("id")`
- `el.textContent = "..."` -> `el.text = "..."`
- `el.style.backgroundColor = "..."` -> `el.set_style("background-color", "...")`
- `el.addEventListener("click", () => { ... })` -> `el.on("click", () { ... })`
- `setTimeout(() => { ... }, ms)` -> `std::las::Time.wait.from_millis(ms, () { ... })`
- `console.log(...)` -> `std::las::println(...)`
- `while (c) { ... }` / `for (...)` -> `loop { if !(c) { break; } ... }`

## Inizializzazione progetto:

- file `config.lason`
```las
load mod core::lason::Config; // importiamo il default impl per Config modificabile

Config::Project = {
  name: "Project-Name",
  version: "2026",
  authors: ["Ale"],
} // Usiamo l'oggetto Project

Config::Dependencies = {} // l'oggetto Dependencies

pub config; // esportiamo 
```
- file `main.las`: logica principale / inizializzazione runtime.
- file `App.lasml`:
```lasml
<export @type("component") @for("main.las") @name("App")> // utilizzabile come componente solo dal file main.las con nome App (<App />)
  load style::style; // importiamo dal file style lo stile style
  
  <p @text="Hello" @id="text_one" />
  
  <button @text="Click me" @on.click {
    let original = text_one.text;
    text_one.text = "Clicked";

    std::las::Time.wait.from_millis(2000, () {
      text_one.text = original;
    });
  } />

  <div @style [ bg.color-#f1f1f1, txt.color-#000, padding-10px-10px-10px-10px ]>
    <p @text("HelloWorld") />
  </div>
</export>
```
- file di style (`.lasml`):
```lasml
<export @type("style") @for("*") @name("index")>
  <style @element("__body__") @style [ // usiamo __body__ o body
    bg.color-#000,
    txt.color-#fff,
    padding-10px-10px-10px-10px, // top, right, bottom, left
  ] />
</export>
```

### Decorator `@style [ ... ]` supportati
- `bg.color-<colore>` -> `background-color`
- `txt.color-<colore>` -> `color`
- `padding-<t>-<r>-<b>-<l>` -> `padding`
- `margin-<t>-<r>-<b>-<l>` -> `margin`
- `radius-<px>` -> `border-radius`
- `font.size-<px>` -> `font-size`
- `width-<val>`, `height-<val>`, `max.width-<val>`
- `border-<width>-<color>` -> `border`

## Uso in HTML (`<script>`)
- `<script type="application/lampscript">` o `<script type="text/lampscript">`: esegue direttamente codice `.las`.
- `<script>` / `<script type="text/javascript">`: transpila automaticamente JS -> `.las` e lo esegue nella VM `LMP0`.
- `<script type="application/lampscript-bytecode">`: predisposto per caricare bytecode binario.
