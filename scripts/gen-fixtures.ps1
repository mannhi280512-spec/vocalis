# Sinh bộ WAV fixture (16 kHz mono 16-bit PCM) phục vụ kiểm thử tích hợp Phase 1.
# - Tiếng Anh: sinh bằng Windows SAPI TTS (có sẵn trên Windows 10/11).
# - Tiếng Việt: dùng giọng "Microsoft An" nếu đã cài; nếu chưa có sẽ hướng dẫn dùng
#   `vocalis.exe --record-fixture` (ADR-10).
# - Tiếng ồn/im lặng: sinh tín hiệu nền thấp (silence_noise.wav) để kiểm chứng Whisper không hallucinate.

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$FixturesDir = Join-Path $RepoRoot "tests\fixtures"
New-Item -ItemType Directory -Path $FixturesDir -Force | Out-Null

Add-Type -AssemblyName System.Speech
$Fmt = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(
    16000,
    [System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen,
    [System.Speech.AudioFormat.AudioChannel]::Mono
)

$Synth = New-Object System.Speech.Synthesis.SpeechSynthesizer

$EnPhrases = @{
    "en_wake.wav"       = "hey computer"
    "en_click.wav"      = "click"
    "en_mouse_grid.wav" = "mouse grid"
}

foreach ($kv in $EnPhrases.GetEnumerator()) {
    $OutFile = Join-Path $FixturesDir $kv.Key
    $Synth.SetOutputToWaveFile($OutFile, $Fmt)
    $Synth.Speak($kv.Value)
    $Synth.SetOutputToNull()
    Write-Host "Generated $OutFile ('$($kv.Value)')"
}

# Kiểm tra giọng tiếng Việt (vi-VN) nếu có.
$ViVoice = $Synth.GetInstalledVoices() | Where-Object { $_.VoiceInfo.Culture.Name -eq "vi-VN" } | Select-Object -First 1
if ($null -ne $ViVoice) {
    $Synth.SelectVoice($ViVoice.VoiceInfo.Name)
    $ViPhrases = @{
        "vi_wake.wav"  = "máy tính ơi"
        "vi_click.wav" = "nhấp chuột"
    }
    foreach ($kv in $ViPhrases.GetEnumerator()) {
        $OutFile = Join-Path $FixturesDir $kv.Key
        $Synth.SetOutputToWaveFile($OutFile, $Fmt)
        $Synth.Speak($kv.Value)
        $Synth.SetOutputToNull()
        Write-Host "Generated $OutFile ('$($kv.Value)')"
    }
} else {
    Write-Host "Note: No vi-VN TTS voice installed (ADR-10). Record real Vietnamese fixtures via:"
    Write-Host "  cargo run -p vocalis -- --record-fixture tests/fixtures/vi_cmd.local.wav --seconds 3"
}
$Synth.Dispose()

# Sinh file silence_noise.wav (2.5 giây tiếng ồn nền biên độ rất thấp ~100/32768, không có tiếng nói).
$NoisePath = Join-Path $FixturesDir "silence_noise.wav"
$SampleRate = 16000
$NumSamples = [int]($SampleRate * 2.5)
$DataSize = $NumSamples * 2
$Ms = New-Object System.IO.MemoryStream
$Bw = New-Object System.IO.BinaryWriter($Ms)
$Bw.Write([System.Text.Encoding]::ASCII.GetBytes("RIFF"))
$Bw.Write([int](36 + $DataSize))
$Bw.Write([System.Text.Encoding]::ASCII.GetBytes("WAVE"))
$Bw.Write([System.Text.Encoding]::ASCII.GetBytes("fmt "))
$Bw.Write([int]16)
$Bw.Write([int16]1)
$Bw.Write([int16]1)
$Bw.Write([int]$SampleRate)
$Bw.Write([int]($SampleRate * 2))
$Bw.Write([int16]2)
$Bw.Write([int16]16)
$Bw.Write([System.Text.Encoding]::ASCII.GetBytes("data"))
$Bw.Write([int]$DataSize)
$Rng = New-Object System.Random(42)
for ($i = 0; $i -lt $NumSamples; $i++) {
    $Sample = [int16]($Rng.Next(-80, 81))
    $Bw.Write($Sample)
}
$Bw.Flush()
[System.IO.File]::WriteAllBytes($NoisePath, $Ms.ToArray())
$Bw.Dispose()
$Ms.Dispose()
Write-Host "Generated $NoisePath (2.5 s low-level background noise)"
