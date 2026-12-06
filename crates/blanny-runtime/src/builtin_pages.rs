pub fn page_for_url(url: &str) -> Option<(&'static str, &'static str)> {
    match url.trim() {
        "blanny://home" | "about:home" | "" => Some(("Blanny Browser — Home", HOME_HTML)),
        "blanny://lampscript" => Some(("LampScript & JS->LAS Runtime", LAMPSCRIPT_HTML)),
        "blanny://demo" => Some(("CSS Animations & Layout Demo", DEMO_HTML)),
        _ => None,
    }
}

const HOME_HTML: &str = r#"<!DOCTYPE html>
<html>
<head>
  <title>Blanny Browser — Home</title>
  <style>
    @keyframes fadeSlideIn {
      from { opacity: 0.0; transform: translateY(12px); }
      to { opacity: 1.0; transform: translateY(0px); }
    }
    @keyframes badgeGlow {
      0% { background-color: #1d4ed8; }
      50% { background-color: #2563eb; }
      100% { background-color: #1d4ed8; }
    }
    body {
      background-color: #f1f5f9;
      color: #0f172a;
      padding: 28px 24px;
    }
    .shell {
      max-width: 860px;
      margin: 0 auto;
    }
    .hero {
      background-color: #0f172a;
      color: #f8fafc;
      padding: 28px 30px;
      border-radius: 14px;
      border: 1px solid #1e293b;
      margin-bottom: 18px;
      animation: fadeSlideIn 0.45s ease-out forwards;
    }
    .badge {
      display: inline-block;
      background-color: #1d4ed8;
      color: #eff6ff;
      padding: 5px 12px;
      border-radius: 999px;
      font-size: 11px;
      font-weight: bold;
      margin-bottom: 12px;
      animation: badgeGlow 3s ease-in-out infinite;
    }
    .hero-title {
      font-size: 32px;
      color: #ffffff;
      margin: 0 0 8px 0;
    }
    .hero-sub {
      color: #cbd5e1;
      font-size: 15px;
      margin: 0;
    }
    .card {
      background-color: #ffffff;
      border: 1px solid #e2e8f0;
      border-radius: 12px;
      padding: 20px 24px;
      margin-bottom: 16px;
    }
    .card-title {
      font-size: 19px;
      color: #0f172a;
      margin: 0 0 8px 0;
    }
    .muted {
      color: #475569;
      font-size: 14px;
    }
    .pill-btn {
      display: inline-block;
      background-color: #eff6ff;
      color: #1d4ed8;
      border: 1px solid #bfdbfe;
      padding: 7px 14px;
      border-radius: 8px;
      font-size: 14px;
      font-weight: bold;
      margin: 6px 8px 4px 0;
    }
    .pill-btn-dark {
      display: inline-block;
      background-color: #0f172a;
      color: #f8fafc;
      padding: 7px 14px;
      border-radius: 8px;
      font-size: 14px;
      font-weight: bold;
      margin: 6px 8px 4px 0;
    }
  </style>
</head>
<body>
  <div class="shell">
    <div class="hero">
      <span class="badge">RUST WORKSPACE + LAMPSCRIPT VM READY</span>
      <h1 class="hero-title">Blanny Browser</h1>
      <p class="hero-sub">
        Browser sperimentale in Rust con DOM ad arena, CSS @keyframes, multi-scheda,
        compilatore LampScript (.las / .lasml) e transpiler JS verso LAS senza Garbage Collector.
      </p>
    </div>

    <div class="card">
      <h2 class="card-title">Esplora le Funzionalita</h2>
      <p>
        I crate del workspace (<code>blanny-dom</code>, <code>blanny-html</code>,
        <code>blanny-css</code>, <code>blanny-layout</code>, <code>blanny-render</code>,
        <code>lampscript-vm</code>, <code>lampscript-lang</code>, <code>blanny-runtime</code>)
        lavorano insieme per eseguire pagine HTML, animazioni CSS, file <code>.lasml</code> e script <code>.las</code>/JS.
      </p>
      <div>
        <a class="pill-btn" href="blanny://lampscript">Prova LampScript &amp; JS-&gt;LAS</a>
        <a class="pill-btn-dark" href="blanny://demo">Demo Animazioni CSS</a>
      </div>
    </div>

    <div class="card">
      <h2 class="card-title">Controlli Finestra &amp; Schede</h2>
      <p class="muted">
        <b>Ctrl+T</b>: Nuova scheda | <b>Ctrl+W</b>: Chiudi scheda | <b>Ctrl+L</b>: Focus barra URL<br>
        <b>Rotella / Frecce / PgUp / PgDn</b>: Scroll verticale | <b>Drag &amp; Drop</b>: Apri file <code>.html</code> o <code>.lasml</code>
      </p>
    </div>
  </div>
</body>
</html>
"#;

const LAMPSCRIPT_HTML: &str = r##"<!DOCTYPE html>
<html>
<head>
  <title>LampScript &amp; JS-&gt;LAS Runtime</title>
  <style>
    body {
      background-color: #f1f5f9;
      color: #0f172a;
      padding: 28px 24px;
    }
    .shell {
      max-width: 860px;
      margin: 0 auto;
    }
    .card {
      background-color: #ffffff;
      border: 1px solid #e2e8f0;
      border-radius: 12px;
      padding: 22px 24px;
      margin-bottom: 16px;
    }
    .status-box {
      background-color: #f8fafc;
      border: 1px solid #cbd5e1;
      border-radius: 8px;
      padding: 12px 16px;
      margin: 10px 0 12px 0;
      font-size: 16px;
      font-weight: bold;
    }
    .btn-js {
      background-color: #0f172a;
      color: #ffffff;
    }
  </style>
</head>
<body>
  <div class="shell">
    <div class="card">
      <h1>LampScript VM + Transpiler JS -&gt; LAS</h1>
      <p>
        Senza Garbage Collector, sia il codice nativo <b>.las</b> sia gli script <b>JavaScript</b>
        vengono compilati in bytecode <code>LMP0</code> ed eseguiti direttamente sul DOM ad arena.
      </p>
      <p><a href="blanny://home">Torna alla Home</a></p>
    </div>

    <div class="card">
      <h2>1. Demo LampScript Nativo (.las)</h2>
      <p>Clicca il bottone per eseguire <code>text_one.text = "Clicked!"</code> e ripristinare dopo 2000ms con <code>std::las::Time.wait.from_millis</code>:</p>
      <div class="status-box" id="text_one">Hello (LampScript target)</div>
      <button id="las_trigger">Esegui LampScript (.las)</button>
    </div>

    <div class="card">
      <h2>2. Demo JavaScript transpilato in LAS</h2>
      <p>Questo blocco usa sintassi JS standard (<code>document.getElementById</code>, <code>addEventListener</code>, <code>setTimeout</code>, <code>style.backgroundColor</code>) convertita automaticamente in <code>.las</code> sicuro:</p>
      <div class="status-box" id="js_status">In attesa di click JS...</div>
      <button class="btn-js" id="js_trigger">Esegui JS -&gt; LAS</button>
    </div>
  </div>

  <script type="application/lampscript">
    load std::las::println;
    las_trigger.on("click", () {
      let original = text_one.text;
      text_one.text = "Clicked! Ripristino tra 2 secondi...";
      std::las::println("LampScript button clicked!");
      std::las::Time.wait.from_millis(2000, () {
        text_one.text = original;
      });
    });
  </script>

  <script>
    const btn = document.getElementById("js_trigger");
    const box = document.getElementById("js_status");
    let count = 0;
    btn.addEventListener("click", () => {
      count++;
      box.textContent = "JS sicuro eseguito via LAS! Click #" + count;
      box.style.backgroundColor = "#dcfce7";
      setTimeout(() => {
        box.style.backgroundColor = "#f8fafc";
      }, 1200);
    });
  </script>
</body>
</html>
"##;

const DEMO_HTML: &str = r#"<!DOCTYPE html>
<html>
<head>
  <title>CSS Animations &amp; Layout Demo</title>
  <style>
    @keyframes slideCard {
      0% { transform: translateX(0px); background-color: #ef4444; }
      50% { transform: translateX(24px); background-color: #f97316; }
      100% { transform: translateX(0px); background-color: #ef4444; }
    }
    @keyframes pulseBox {
      from { opacity: 0.45; transform: scale(0.98); }
      to { opacity: 1.0; transform: scale(1.0); }
    }
    @keyframes colorWave {
      0% { background-color: #3b82f6; }
      50% { background-color: #8b5cf6; }
      100% { background-color: #3b82f6; }
    }
    body {
      background-color: #0f172a;
      color: #f8fafc;
      padding: 28px 24px;
    }
    .container {
      max-width: 780px;
      margin: 0 auto;
      background-color: #1e293b;
      padding: 24px;
      border-radius: 14px;
      border: 1px solid #334155;
    }
    .anim-slide {
      background-color: #ef4444;
      border-radius: 8px;
      margin: 12px 0;
      padding: 14px 18px;
      color: #ffffff;
      font-weight: bold;
      animation: slideCard 2.4s ease-in-out infinite;
    }
    .anim-pulse {
      background-color: #10b981;
      border-radius: 8px;
      margin: 12px 0;
      padding: 14px 18px;
      color: #052e16;
      font-weight: bold;
      animation: pulseBox 1.2s ease-in-out infinite alternate;
    }
    .anim-wave {
      background-color: #3b82f6;
      border-radius: 10px;
      padding: 18px;
      margin: 12px 0;
      color: #ffffff;
      animation: colorWave 3s linear infinite;
    }
    .inner-box {
      background-color: #e0f2fe;
      color: #0c4a6e;
      padding: 12px 14px;
      border-radius: 8px;
      margin-bottom: 10px;
    }
    a { color: #93c5fd; }
  </style>
</head>
<body>
  <div class="container">
    <h1>Demo Animazioni CSS (@keyframes) &amp; Layout</h1>
    <p>
      Supporto nativo a <code>@keyframes</code>, <code>animation</code>, <code>opacity</code>,
      <code>transform</code> (translate/scale) e interpolazione colori.
      <a href="blanny://home">Torna alla Home</a>
    </p>
    <div class="anim-slide">Animazione slide + colore (@keyframes slideCard, 2.4s infinite)</div>
    <div class="anim-pulse">Animazione pulse opacity + scale (1.2s alternate infinite)</div>
    <div class="anim-wave">
      <div class="inner-box">Contenitore interno con testo wrapping e badge <code>monospace</code> pulito.</div>
      <p>Sfondo animato con transizione continua blu/viola.</p>
    </div>
  </div>
</body>
</html>
"#;
