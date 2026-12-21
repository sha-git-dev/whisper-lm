# Collects the graphics-card engines that go inside the Windows app, in binaries/engines.
# They come from the project's own bin folder (scripts/setup.ps1 fills it) or, if that is empty, from the same pinned downloads.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$tauri = Split-Path -Parent $PSScriptRoot
$bin = Join-Path (Split-Path -Parent (Split-Path -Parent $tauri)) 'bin'
$out = Join-Path $tauri 'binaries\engines'

$engines = @(
    @{
        Name = 'whisper'
        From = 'whisper\Release'
        Url = 'https://github.com/lemonade-sdk/whisper.cpp-builds/releases/download/v1.8.4/whisper-bin-x64-vulkan.zip'
        Hash = 'e31ca33a055162f49f1460edfb0c2134025816b6fb44a3a77854242df28e55f9'
        Files = 'whisper-server.exe', 'whisper.dll', 'ggml.dll', 'ggml-base.dll', 'ggml-cpu.dll', 'ggml-vulkan.dll'
    },
    @{
        Name = 'llama'
        From = 'llama'
        Url = 'https://github.com/ggml-org/llama.cpp/releases/download/b12374/llama-b12374-bin-win-vulkan-x64.zip'
        Hash = '2130d091bbd842b6a3ba9b9b6ae6cfdf9507089ceb1d3152fac165726b35cc8c'
        Files = 'llama-server.exe', 'llama-server-impl.dll', 'llama-common.dll', 'llama.dll', 'mtmd.dll', 'ggml.dll',
            'ggml-base.dll', 'ggml-vulkan.dll', 'ggml-cpu-*.dll', 'libomp.dll', 'LICENSE-LLVM-OpenMP'
    }
)
# Both engines need Microsoft's C++ files, which a new PC may not have.
$runtime = 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll'

if (Test-Path $out) { Remove-Item -Recurse -Force $out }
foreach ($engine in $engines) {
    $from = Join-Path $bin $engine.From
    $temp = $null
    if (-not (Test-Path (Join-Path $from $engine.Files[0]))) {
        $temp = Join-Path ([IO.Path]::GetTempPath()) ("whisperlm-" + [Guid]::NewGuid())
        New-Item -ItemType Directory -Path $temp | Out-Null
        $zip = Join-Path $temp 'engine.zip'
        Invoke-WebRequest -UseBasicParsing -Uri $engine.Url -OutFile $zip
        if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $engine.Hash) { throw "$($engine.Name): the download is not the expected file." }
        Expand-Archive $zip -DestinationPath (Join-Path $temp 'files')
        $from = (Get-ChildItem (Join-Path $temp 'files') -Recurse -Filter $engine.Files[0] | Select-Object -First 1).DirectoryName
    }
    $to = Join-Path $out $engine.Name
    New-Item -ItemType Directory -Force -Path $to | Out-Null
    foreach ($file in $engine.Files) {
        $found = @(Get-ChildItem (Join-Path $from $file))
        if (-not $found) { throw "$($engine.Name): $file is missing." }
        $found | Copy-Item -Destination $to
    }
    foreach ($file in $runtime) { Copy-Item (Join-Path $env:SystemRoot "System32\$file") $to }
    if ($temp) { Remove-Item -Recurse -Force $temp }
}
Get-ChildItem $out -Recurse -File | Measure-Object Length -Sum | ForEach-Object { "Engines: $($_.Count) files, $([int]($_.Sum / 1MB)) MB" }
