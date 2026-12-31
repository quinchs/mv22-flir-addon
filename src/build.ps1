param(
    [Parameter(Mandatory)][string]$Dcs
)
$ErrorActionPreference = 'Stop'
$src = $PSScriptRoot
$out = Join-Path (Split-Path -Parent $src) 'out'
$bin = Join-Path $Dcs 'bin'
if (-not (Test-Path "$bin\edCore.dll")) { throw "No DCS at $Dcs. Pass its folder with -Dcs." }

function Invoke-Step([string]$Name, [scriptblock]$Step) {
    Write-Host "== $Name"
    & $Step
    if ($LASTEXITCODE -ne 0) {
        Write-Host "`nBuild stopped at: $Name. Nothing in out\ was changed." -ForegroundColor Red
        exit 1
    }
}

$oldBin = $env:DCS_BIN
# From here so cargo reads .cargo\config.toml
Push-Location "$src\camera"
try {
    $env:DCS_BIN = $bin
    Invoke-Step 'Check the installed DCS' {
        uv run --no-project --quiet --with pefile --with capstone python "$src\tools\check-dcs.py" $bin
    }
    Invoke-Step 'Test the DLL against DCS' { cargo test --quiet }
    Invoke-Step 'Build the DLL' { cargo build --release --quiet }
} finally {
    Pop-Location
    $env:DCS_BIN = $oldBin
}

if (Test-Path $out) { Remove-Item $out -Recurse -Force }
Copy-Item "$src\lua" $out -Recurse
New-Item -ItemType Directory "$out\Scripts\OspreyFlir" | Out-Null
Copy-Item "$src\camera\target\release\OspreyFlir.dll" "$out\Scripts\OspreyFlir"

Write-Host "`nBuilt. Copy what's in $out into Saved Games\DCS:"
Get-ChildItem $out -Recurse -File | ForEach-Object { '  ' + $_.FullName.Substring($out.Length + 1) }
