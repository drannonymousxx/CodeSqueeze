param(
    [Parameter(Mandatory=$true)][string]$Archive,
    [Parameter(Mandatory=$true)][string]$Sha256,
    [string]$BinDirectory = (Join-Path $env:LOCALAPPDATA 'Programs\ContextSqueeze\bin'),
    [switch]$Replace
)
$ErrorActionPreference = 'Stop'
$lockStream = $null
$stageDirectory = $null
$previous = $null
$published = $false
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
    $inputStream = [IO.File]::OpenRead($snapshot)
    $hasher = [Security.Cryptography.SHA256]::Create()
    try {
        $digest = [BitConverter]::ToString($hasher.ComputeHash($inputStream)).Replace('-', '')
    } finally {
        $hasher.Dispose()
        $inputStream.Dispose()
    }
    if ($digest -ne $Sha256) {
        throw 'Archive checksum mismatch.'
    }
    if (-not ('System.IO.Compression.ZipFile' -as [type])) {
        [Reflection.Assembly]::Load('System.IO.Compression.FileSystem, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089') | Out-Null
    }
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
        $previous = Join-Path $stageDirectory 'previous.exe'
        for ($attempt = 0; $attempt -lt 21; $attempt++) {
            try {
                [IO.File]::Replace($candidate, $binary, $previous)
                break
            } catch {
                if ([IO.File]::Exists($previous) -or -not $_.Exception.InnerException) { throw }
                $code = $_.Exception.InnerException.HResult -band 0xffff
                if ($code -notin @(32, 33)) { throw }
                if ($attempt -eq 20) { throw 'The executable is in use. Close ContextSqueeze clients and try again.' }
                [Threading.Thread]::Sleep(250)
            }
        }
    } else {
        [IO.File]::Move($candidate, $binary)
    }
    $published = $true
    Write-Output "Installed $binary"
} catch {
    if ($previous -and [IO.File]::Exists($previous) -and -not [IO.File]::Exists($binary)) {
        try { [IO.File]::Move($previous, $binary) } catch {
            Write-Warning "The previous executable is available at $previous"
        }
    }
    Write-Error "ContextSqueeze install: $($_.Exception.Message)" -ErrorAction Continue
    exit 1
} finally {
    if ($stageDirectory -and [IO.Directory]::Exists($stageDirectory)) {
        foreach ($name in @('candidate.exe', 'download.zip')) { [IO.File]::Delete((Join-Path $stageDirectory $name)) }
        if ($published -and $previous) { [IO.File]::Delete($previous) }
        if ($previous -and [IO.File]::Exists($previous)) {
            Write-Warning "Kept the previous executable at $previous"
        } else {
            [IO.Directory]::Delete($stageDirectory)
        }
    }
    if ($lockStream) {
        $lockStream.Dispose()
        [IO.File]::Delete($lock)
    }
}
