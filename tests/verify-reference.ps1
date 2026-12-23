# Compare the release processor with the independent FFmpeg ebur128 filter.
param([string]$Ffmpeg = 'ffmpeg')
$ErrorActionPreference = 'Stop'
$project = Split-Path -Parent $PSScriptRoot
Push-Location $project
try {
    cargo build --release --locked --example check_master
    if ($LASTEXITCODE) { throw 'check_master build failed' }
    $folder = (New-Item -ItemType Directory (Join-Path ([IO.Path]::GetTempPath()) ("kaudio-reference-" + [guid]::NewGuid()))).FullName
    foreach ($rate in 44100,48000) {
        $cases = @{
            tone = '0.35*sin(2*PI*997*t)'
            quiet = '0.015*sin(2*PI*997*t)'
            intersample = '0.78*sin(PI*n/2+PI/4)'
            burst = 'if(lt(mod(t\,0.35)\,0.008)\,0.98*sin(PI*n/3+0.7)\,0.02*sin(2*PI*440*t))'
            dense = '0.5*sin(0.49*PI*n)+0.22*sin(2*PI*213*t)+0.17*sin(2*PI*3368*t)'
        }
        foreach ($name in ($cases.Keys | Sort-Object)) {
            $inFile = Join-Path $folder "$rate-$name-in.f32"
            $outFile = Join-Path $folder "$rate-$name-out.f32"
            $wave = $cases[$name]
            & $Ffmpeg -hide_banner -loglevel error -f lavfi -i "aevalsrc=${wave}|${wave}:s=${rate}:d=5" -f f32le $inFile
            if ($LASTEXITCODE) { throw "Fixture failed: $name" }
            $result = & ./target/release/examples/check_master.exe $inFile $outFile --rate $rate --ceiling -6
            if ($LASTEXITCODE) { throw "Master failed: $name" }
            $meters = $result | ConvertFrom-Json
            $output = & $Ffmpeg -hide_banner -nostats -f f32le -ar $rate -ac 2 -i $outFile -af ebur128=peak=true -f null NUL 2>&1 | Out-String
            if ($LASTEXITCODE -or $output -notmatch 'Peak:\s*([-\d.]+) dBFS') { throw "Reference meter failed: $name" }
            $peak = [double]::Parse($Matches[1], [cultureinfo]::InvariantCulture)
            if ($peak -gt -6.0) { throw "$rate $name exceeds -6 dBTP: $peak" }
            if ($name -in 'tone','quiet' -and $output -match 'Integrated loudness:\s*I:\s*([-\d.]+) LUFS') {
                $lufs = [double]::Parse($Matches[1],[cultureinfo]::InvariantCulture)
                if ([Math]::Abs($meters.last_short_term_lufs[1] - $lufs) -gt 0.2) { throw "${name}: loudness mismatch" }
            }
            [pscustomobject]@{Rate=$rate; Signal=$name; KAudio_dBTP=$meters.output_max_dbtp; FFmpeg_dBTP=$peak}
            Remove-Item -LiteralPath $inFile,$outFile
        }
    }
    Remove-Item -LiteralPath $folder
} finally { Pop-Location }
