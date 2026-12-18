# Builds data/dictionaries/{ru,en}.txt from permissively licensed sources.
#
# Sources and licenses are documented in data/dictionaries/SOURCES.md.
# Requires Windows PowerShell 5.1+ and network access on first run.
#
# Output format: UTF-8, one "word<TAB>rank" per line, rank 0 = most frequent.
# The file is intentionally left unsorted; build.rs sorts it before creating
# the fst.

param(
    [string]$WorkDir = (Join-Path $env:TEMP "rswitcher-dictionaries"),
    [string]$OutputDir = (Join-Path $PSScriptRoot "..\data\dictionaries")
)

$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force -Path $WorkDir | Out-Null
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null

$ruFreqUrl = "https://raw.githubusercontent.com/Digital-Pushkin-Lab/Russian-Word-Frequency-Lists-for-Children/main/wordlist_detcorpus_50000.csv"
$ruFormsUrl = "https://raw.githubusercontent.com/danakt/russian-words/master/russian.txt"
$enWordsUrl = "https://raw.githubusercontent.com/bitrice/english-words-by-frequency/master/wiktionary_words.zip"

function Get-Source([string]$Url, [string]$Path) {
    if (-not (Test-Path $Path)) {
        Write-Host "downloading $Url"
        Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $Path
    }
}

# Merges a committed word<TAB>rank file over the generated ranks. Curated
# entries only win when the generated rank is worse (higher).
function Merge-Extra([string]$Lang, $Target) {
    $path = Join-Path $PSScriptRoot "..\data\dictionaries\extra_$Lang.txt"
    if (-not (Test-Path $path)) { return }
    $reader = New-Object System.IO.StreamReader($path, [System.Text.Encoding]::UTF8)
    try {
        while ($null -ne ($line = $reader.ReadLine())) {
            $line = $line.Trim()
            if ($line.Length -eq 0 -or $line.StartsWith('#')) { continue }
            $parts = $line.Split("`t")
            if ($parts.Length -ne 2) { continue }
            $word = $parts[0].Trim().ToLowerInvariant()
            $rank = [uint32]$parts[1]
            if (-not $Target.ContainsKey($word) -or $Target[$word] -gt $rank) {
                $Target[$word] = $rank
            }
        }
    }
    finally { $reader.Dispose() }
}

Get-Source $ruFreqUrl (Join-Path $WorkDir "ru_freq.csv")
Get-Source $ruFormsUrl (Join-Path $WorkDir "ru_forms.txt")
Get-Source $enWordsUrl (Join-Path $WorkDir "en_words.zip")

# --- Russian: frequency-ranked lemmas (CC0) --------------------------------
$ruRanks = New-Object 'System.Collections.Generic.Dictionary[string,uint32]'
$reader = New-Object System.IO.StreamReader((Join-Path $WorkDir "ru_freq.csv"), [System.Text.Encoding]::UTF8)
try {
    $null = $reader.ReadLine() # header: lemma,abs_frequency,ipm
    $rank = [uint32]0
    while ($null -ne ($line = $reader.ReadLine())) {
        $lemma = ($line -split ',')[0].Trim().ToLowerInvariant()
        if ($lemma -match '^[\u0430-\u044f\u0451]{1,24}$' -and -not $ruRanks.ContainsKey($lemma)) {
            $ruRanks.Add($lemma, $rank)
            $rank++
        }
    }
}
finally { $reader.Dispose() }
Write-Host "ru lemmas: $($ruRanks.Count)"

# --- Russian: word forms (MIT), flat rank below every ranked lemma ----------
$formRank = [uint32]$ruRanks.Count
$ruForms = New-Object 'System.Collections.Generic.HashSet[string]'
$reader = New-Object System.IO.StreamReader((Join-Path $WorkDir "ru_forms.txt"), [System.Text.Encoding]::GetEncoding(1251))
try {
    while ($null -ne ($line = $reader.ReadLine())) {
        $word = $line.Trim().ToLowerInvariant()
        if ($word -match '^[\u0430-\u044f\u0451]{1,24}$') { $null = $ruForms.Add($word) }
    }
}
finally { $reader.Dispose() }
foreach ($word in $ruForms) {
    if (-not $ruRanks.ContainsKey($word)) { $ruRanks.Add($word, $formRank) }
}
Merge-Extra "ru" $ruRanks
Write-Host "ru total: $($ruRanks.Count)"

$writer = New-Object System.IO.StreamWriter((Join-Path $OutputDir "ru.txt"), $false, (New-Object System.Text.UTF8Encoding($false)))
try {
    $writer.WriteLine("# Russian dictionary. Sources and licenses: SOURCES.md")
    $writer.WriteLine("# Format: word<TAB>rank (0 = most frequent).")
    foreach ($entry in $ruRanks.GetEnumerator()) {
        $writer.WriteLine("$($entry.Key)`t$($entry.Value)")
    }
}
finally { $writer.Dispose() }

# --- English: frequency-ranked words (Unlicense) ----------------------------
$enDir = Join-Path $WorkDir "en"
if (-not (Test-Path $enDir)) {
    Expand-Archive -Path (Join-Path $WorkDir "en_words.zip") -DestinationPath $enDir
}
$enSource = Get-ChildItem $enDir -Recurse -File | Select-Object -First 1

$enRanks = New-Object 'System.Collections.Generic.Dictionary[string,uint32]'
$reader = New-Object System.IO.StreamReader($enSource.FullName, [System.Text.Encoding]::UTF8)
try {
    $rank = [uint32]0
    while ($null -ne ($line = $reader.ReadLine()) -and $rank -lt 50000) {
        $word = ($line -split ' ')[0].ToLowerInvariant()
        if ($word -match '^[a-z]{1,24}$' -and -not $enRanks.ContainsKey($word)) {
            $enRanks.Add($word, $rank)
            $rank++
        }
    }
}
finally { $reader.Dispose() }
Merge-Extra "en" $enRanks
Write-Host "en words: $($enRanks.Count)"

$writer = New-Object System.IO.StreamWriter((Join-Path $OutputDir "en.txt"), $false, (New-Object System.Text.UTF8Encoding($false)))
try {
    $writer.WriteLine("# English dictionary. Sources and licenses: SOURCES.md")
    $writer.WriteLine("# Format: word<TAB>rank (0 = most frequent).")
    foreach ($entry in $enRanks.GetEnumerator()) {
        $writer.WriteLine("$($entry.Key)`t$($entry.Value)")
    }
}
finally { $writer.Dispose() }

# Compile the text lists into the fst maps embedded by rswitcher-core.
Push-Location (Join-Path $PSScriptRoot "..")
try {
    & cargo run -q -p rswitcher-core --example build_fst -- (Join-Path $OutputDir "ru.txt") (Join-Path $OutputDir "ru.fst")
    if ($LASTEXITCODE -ne 0) { throw "building ru.fst failed" }
    & cargo run -q -p rswitcher-core --example build_fst -- (Join-Path $OutputDir "en.txt") (Join-Path $OutputDir "en.fst")
    if ($LASTEXITCODE -ne 0) { throw "building en.fst failed" }
}
finally { Pop-Location }

Write-Host "done: $OutputDir"
