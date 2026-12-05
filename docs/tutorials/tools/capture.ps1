# Capture the tutorial screenshots: one run of Vista Forge per state (the tut-... states in
# src/ui/tutorial_shots.rs), raw PNGs into a temporary folder. Build first: cargo build --release.
# The result pictures come from (PowerShell):
#   $env:VF_SHOTS = "$env:TEMP\vista-forge-tutorial\renders"
#   cargo test --release tutorial_renders -- --ignored
#   cargo test --release advanced_renders -- --ignored   (tutorials 10 to 13)
# Then convert.ps1 makes the WebP pictures in ..\images.
# Usage: capture.ps1 [state ...]   (no arguments: all of them)
param([string[]]$Only)
$repo = (Resolve-Path (Join-Path $PSScriptRoot "..\..\..")).Path
$out = Join-Path ([IO.Path]::GetTempPath()) "vista-forge-tutorial\raw"
New-Item -ItemType Directory -Force $out | Out-Null
$states = @(
  "tut1-studio", "tut1-selected", "tut1-edit", "tut1-skyfog", "tut1-top", "tut1-rendered",
  "tut2-new", "tut2-shapes", "tut2-boolean", "tut2-material", "tut2-import", "tut2-align", "tut2-rings", "tut2-light", "tut2-camera", "tut2-render",
  "tut3-timeline", "tut3-pathlab", "tut3-director", "tut3-render-window",
  "tut4-diamonds", "tut4-rows", "tut4-loop", "tut4-evolve", "tut4-sky", "tut4-clip", "tut4-render",
  "tut5-terrain", "tut5-water", "tut5-scatter", "tut5-sky", "tut5-wire",
  "tut6-composer", "tut6-glass", "tut6-volume",
  "tut7-docsetup",
  "tut8-library",
  "tut9-strip", "tut9-window", "tut9-zoom", "tut9-picked", "tut9-curves",
  "tut10-terrain", "tut10-landscape",
  "tut11-rock", "tut11-grass", "tut11-paint",
  "tut12-sun", "tut12-cloudsea",
  "tut13-options"
)
if ($Only) { $states = $Only }
foreach ($s in $states) {
  $png = Join-Path $out "$s.png"
  $t = Measure-Command {
    $p = Start-Process "$repo\target\release\vista-forge.exe" -ArgumentList "--screenshot", "`"$png`"", "--open", $s -WorkingDirectory $repo -Wait -PassThru -NoNewWindow
  }
  "{0,-22} {1,5:N1} s  {2}" -f $s, $t.TotalSeconds, $(if (Test-Path $png) { "ok" } else { "MISSING" })
}
