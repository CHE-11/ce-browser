# Windows library tests need the Common Controls v6 manifest supplied by
# Tauri for the application binary. Scope these linker flags to the harness.
param([Parameter(ValueFromRemainingArguments)][string[]]$Filters)
$ErrorActionPreference = "Stop"
$manifest = Join-Path $PSScriptRoot "../src-tauri/Cargo.toml"
$dependency = "link-arg=/MANIFESTDEPENDENCY:`"type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'`""
$harness = cargo rustc --manifest-path $manifest --lib --profile test --message-format=json-render-diagnostics -- -C link-arg=/MANIFEST:EMBED -C $dependency |
    ForEach-Object {
        $artifact = $_ | ConvertFrom-Json
        if ($artifact.profile.test -and $artifact.target.name -eq "ce_browser_lib" -and $artifact.executable) {
            $artifact.executable
        }
    }
if ($LASTEXITCODE -ne 0 -or !$harness) { throw "Rust test executable was not built" }
& $harness @Filters
exit $LASTEXITCODE
