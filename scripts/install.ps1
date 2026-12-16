param(
    [Parameter(Mandatory=$true)][string]$Archive,
    [Parameter(Mandatory=$true)][string]$Sha256,
    [string]$BinDirectory = (Join-Path $env:LOCALAPPDATA 'Programs\ContextSqueeze\bin'),
    [switch]$Replace
)
$ErrorActionPreference = 'Stop'
$lockStream = $null
$stageDirectory = $null
try {
    $architecture = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
    if ($architecture -ne 'AMD64') { throw 'No archive for this Windows architecture.' }
    if ($Sha256 -cnotmatch '\A[0-9a-f]{64}\z') { throw 'Expected a lowercase SHA-256.' }
    if ($BinDirectory -notmatch '\A[A-Za-z]:[\\/]') { throw 'Use an absolute local bin directory.' }
    $source = Get-Item -LiteralPath $Archive
    if ($source.PSIsContainer -or $source.Name -notmatch '\Acontextsqueeze-[0-9A-Za-z.-]+-x86_64-pc-windows-msvc\.zip\z') {
        throw 'Expected the Windows x86_64 ZIP archive.'
    }
    $directory = [IO.Directory]::CreateDirectory($BinDirectory)
    if ($directory.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'The bin directory is a reparse point.' }
    $binary = Join-Path $directory.FullName 'contextsqueeze.exe'
    $lock = Join-Path $directory.FullName '.contextsqueeze-install.lock'
    $lockStream = [IO.File]::Open($lock, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
    $existing = Get-Item -LiteralPath $binary -ErrorAction SilentlyContinue
    if ($existing) {
        if ($existing.PSIsContainer -or ($existing.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'The installation path is not a regular executable file.'
        }
        if (-not $Replace) { throw 'An executable already exists here. Use -Replace to upgrade.' }
    }
    $stageDirectory = Join-Path $directory.FullName ('.contextsqueeze-stage-' + [Guid]::NewGuid())
    [IO.Directory]::CreateDirectory($stageDirectory) | Out-Null
    $snapshot = Join-Path $stageDirectory 'download.zip'
    $candidate = Join-Path $stageDirectory 'candidate.exe'
    [IO.File]::Copy($source.FullName, $snapshot, $false)
    if ((Get-FileHash -LiteralPath $snapshot -Algorithm SHA256).Hash -ne $Sha256) {
        throw 'Archive checksum mismatch.'
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead($snapshot)
    try {
        $names = @($zip.Entries | ForEach-Object FullName)
        $allowed = @('contextsqueeze.exe', 'THIRD-PARTY-NOTICES.txt', 'LICENSE')
        if (@($names | Where-Object { $_ -cnotin $allowed }).Count -or
            @($names | Where-Object { $_ -ceq 'contextsqueeze.exe' }).Count -ne 1 -or
            @($names | Where-Object { $_ -ceq 'THIRD-PARTY-NOTICES.txt' }).Count -ne 1 -or
            @($names | Where-Object { $_ -ceq 'LICENSE' }).Count -gt 1) {
            throw 'Unexpected archive contents.'
        }
        $entry = $zip.GetEntry('contextsqueeze.exe')
        if ($entry.Length -le 0 -or $entry.Length -ge 64MB) { throw 'Archive executable size is invalid.' }
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $candidate)
    } finally {
        $zip.Dispose()
    }
    if ($existing) {
        $current = Get-Item -LiteralPath $binary
        if ($current.PSIsContainer -or ($current.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'The installation path changed.'
        }
        [IO.File]::Replace($candidate, $binary, (Join-Path $stageDirectory 'previous.exe'))
    } else {
        [IO.File]::Move($candidate, $binary)
    }
    Write-Output "Installed $binary"
} catch {
    Write-Error "ContextSqueeze install: $($_.Exception.Message)" -ErrorAction Continue
    exit 1
} finally {
    if ($stageDirectory) {
        foreach ($name in @('candidate.exe', 'download.zip', 'previous.exe')) { [IO.File]::Delete((Join-Path $stageDirectory $name)) }
        [IO.Directory]::Delete($stageDirectory)
    }
    if ($lockStream) {
        $lockStream.Dispose()
        [IO.File]::Delete($lock)
    }
}
