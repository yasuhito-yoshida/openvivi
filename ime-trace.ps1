param([switch]$TestOnly, [switch]$BuildOnly, [switch]$RunBuilt)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
$previous = $env:OPENVIVI_IME_TRACE
try {
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss-fff'
    $env:OPENVIVI_IME_TRACE = 'enabled'
    if ($RunBuilt) {
        $log = "$PSScriptRoot/target/ime-trace-$stamp.log"
        Write-Host "IME log: $log"
        $app = Start-Process -FilePath "$PSScriptRoot/target/ime-build/debug/openvivi.exe" -RedirectStandardError $log -PassThru -Wait
        if ($app.ExitCode) { throw "OpenViVi exited with $($app.ExitCode)" }
        return
    }
    $hostTriple = ((rustc -vV | Select-String '^host: ').Line -split ' ')[1]
    $meta = cargo metadata --format-version 1 --locked --filter-platform $hostTriple | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'cargo metadata failed' }
    $egui = $meta.packages | Where-Object { $_.name -eq 'egui' -and $_.version -eq '0.31.1' }
    if (!$egui) { throw 'Expected egui 0.31.1' }
    $dest = Join-Path $PSScriptRoot "target/ime-$stamp"
    New-Item -ItemType Directory -Path $dest | Out-Null
    Copy-Item src,assets,spec,Cargo.toml,Cargo.lock -Destination $dest -Recurse
    Copy-Item -LiteralPath (Split-Path $egui.manifest_path) -Destination "$dest/egui" -Recurse
    Add-Content "$dest/Cargo.toml" -Encoding ascii -Value @'

[patch.crates-io]
egui = { path = "egui" }
'@
    $builder = "$dest/egui/src/widgets/text_edit/builder.rs"
    $code = [IO.File]::ReadAllText($builder)
    $hooks = @{
        'ImeEvent::Commit(prediction) => {' = @'
        if std::env::var("OPENVIVI_IME_TRACE").as_deref() == Ok("enabled") {
            use std::io::Write as _;
            let actual = cursor_range.secondary.ccursor.index;
            let expected = state.ime_cursor_range.secondary.ccursor.index;
            let accepted = !prediction.is_empty() && prediction != "\n" && prediction != "\r" && actual == expected;
            let _ = writeln!(std::io::stderr().lock(), "[IME] pass={} egui.commit id={id:?} enabled={} actual={actual} expected={expected} accepted={accepted}", ui.ctx().cumulative_pass_nr(), state.ime_enabled);
        }
'@
        'if state.ime_enabled && (response.gained_focus() || response.lost_focus()) {' = @'
        if std::env::var("OPENVIVI_IME_TRACE").as_deref() == Ok("enabled") {
            use std::io::Write as _;
            let _ = writeln!(std::io::stderr().lock(), "[IME] pass={} egui.reset id={id:?} gained={} lost={}", ui.ctx().cumulative_pass_nr(), response.gained_focus(), response.lost_focus());
        }
'@
    }
    foreach ($key in $hooks.Keys) {
        if ($code.IndexOf($key) -lt 0 -or $code.IndexOf($key) -ne $code.LastIndexOf($key)) { throw "Unexpected egui source: $key" }
        $code = $code.Replace($key, $key + [Environment]::NewLine + $hooks[$key])
    }
    [IO.File]::WriteAllText($builder, $code)
    $options = @('--manifest-path', "$dest/Cargo.toml", '--target-dir', "$PSScriptRoot/target/ime-build", '--offline')
    if ($TestOnly) {
        cargo test @options -- ime_enter ime_focus_round_trip ime_body_split codex_instruction_focus --nocapture --test-threads=1
        if ($LASTEXITCODE) { throw 'Diagnostic test failed' }
    } else {
        cargo build @options
        if ($LASTEXITCODE) { throw 'Diagnostic build failed' }
        if (!$BuildOnly) {
            & $PSCommandPath -RunBuilt
        }
    }
} finally {
    $env:OPENVIVI_IME_TRACE = $previous
    Pop-Location
}

