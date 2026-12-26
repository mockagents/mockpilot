<#
.SYNOPSIS
Run all SDK conformance suites sequentially against an explicitly supplied disposable server.
.DESCRIPTION
The tests RESET the supplied server before and after each suite. This script never starts
or discovers services. Provide both URLs explicitly, even if environment variables exist.
.PARAMETER JavaHome
Optional JDK directory, useful on Windows where a javapath shim may not launch correctly.
.PARAMETER ValidateOnly
Validate parameters and installed tools without contacting the server or running tests.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][ValidateNotNullOrEmpty()][string]$AdminUrl,
    [Parameter(Mandatory = $true)][ValidateNotNullOrEmpty()][string]$MockUrl,
    [string]$ApiKey = $env:MOCKPILOT_API_KEY,
    [string]$CacheRoot = (Join-Path ([System.IO.Path]::GetTempPath()) 'mockpilot-sdk-cache'),
    [string]$LogDirectory,
    [string]$JavaHome,
    [switch]$ValidateOnly
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
foreach ($entry in @{ AdminUrl = $AdminUrl; MockUrl = $MockUrl }.GetEnumerator()) {
    $uri = $null
    if (-not [Uri]::TryCreate($entry.Value, [UriKind]::Absolute, [ref]$uri) -or
        $uri.Scheme -notin @('http', 'https') -or $uri.UserInfo -or $uri.Query -or $uri.Fragment) {
        throw "$($entry.Key) must be an absolute HTTP(S) URL without credentials, query, or fragment."
    }
}
if ($JavaHome -and -not (Test-Path -LiteralPath (Join-Path $JavaHome 'bin/java.exe'))) {
    if (-not (Test-Path -LiteralPath (Join-Path $JavaHome 'bin/java'))) {
        throw 'JavaHome must identify an installed JDK directory.'
    }
}
$windowsHost = [Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT
$npmCommand = if ($windowsHost) { 'npm.cmd' } else { 'npm' }
$mavenCommand = if ($windowsHost) { 'mvn.cmd' } else { 'mvn' }
$commands = @{}
foreach ($name in @('python', 'go', $npmCommand, $mavenCommand)) {
    # Multiple installed versions may appear on PATH; use normal first-match resolution.
    $commands[$name] = @(Get-Command $name -CommandType Application -ErrorAction Stop)[0].Source
}
if ($ValidateOnly) {
    Write-Host 'Parameters and required command paths validated. No services contacted; no tests run.'
    return
}

$CacheRoot = [System.IO.Path]::GetFullPath($CacheRoot)
if (-not $LogDirectory) {
    $LogDirectory = Join-Path $CacheRoot ('results/' + [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ'))
}
$LogDirectory = [System.IO.Path]::GetFullPath($LogDirectory)
$cacheFolders = @('npm', 'go-build', 'go-mod', 'm2', 'python')
foreach ($folder in $cacheFolders) {
    New-Item -ItemType Directory -Path (Join-Path $CacheRoot $folder) -Force | Out-Null
}
New-Item -ItemType Directory -Path $LogDirectory -Force | Out-Null
$overrides = @{
    MOCKPILOT_ADMIN_URL = $AdminUrl.TrimEnd('/')
    MOCKPILOT_MOCK_URL = $MockUrl.TrimEnd('/')
    MOCKPILOT_API_KEY = $ApiKey
    PYTHONPATH = (Join-Path $PSScriptRoot 'python/src')
    PYTHONDONTWRITEBYTECODE = '1'
    PYTEST_DISABLE_PLUGIN_AUTOLOAD = '1'
    PIP_CACHE_DIR = (Join-Path $CacheRoot 'python')
    npm_config_cache = (Join-Path $CacheRoot 'npm')
    GOCACHE = (Join-Path $CacheRoot 'go-build')
    GOMODCACHE = (Join-Path $CacheRoot 'go-mod')
}
if ($JavaHome) { $overrides['JAVA_HOME'] = [System.IO.Path]::GetFullPath($JavaHome) }
$originalEnvironment = @{}
foreach ($key in $overrides.Keys) {
    $originalEnvironment[$key] = [Environment]::GetEnvironmentVariable($key, 'Process')
}
$results = [System.Collections.Generic.List[object]]::new()
function Invoke-Suite {
    param([string]$Name, [string]$Directory, [string]$Executable, [string[]]$Arguments)
    $log = Join-Path $LogDirectory ($Name + '.log')
    $started = [DateTime]::UtcNow
    $code = 1
    Write-Host "Running $Name; log: $log"
    Push-Location -LiteralPath $Directory
    try {
        # Native stderr is diagnostic output, not a PowerShell terminating error.
        $ErrorActionPreference = 'Continue'
        & $Executable @Arguments 2>&1 | ForEach-Object {
            $line = $_.ToString()
            Add-Content -LiteralPath $log -Value $line -Encoding utf8
            Write-Host $line
        }
        $code = $LASTEXITCODE
        if ($null -eq $code) { $code = 1 }
    } catch {
        Add-Content -LiteralPath $log -Value $_.Exception.Message -Encoding utf8
        Write-Warning "$Name failed to execute. See $log."
    } finally {
        Pop-Location
    }
    $results.Add([pscustomobject]@{
        suite = $Name
        exitCode = $code
        passed = ($code -eq 0)
        startedAtUtc = $started.ToString('o')
        durationSeconds = [Math]::Round(([DateTime]::UtcNow - $started).TotalSeconds, 3)
        log = $log
    })
}
try {
    foreach ($key in $overrides.Keys) {
        [Environment]::SetEnvironmentVariable($key, $overrides[$key], 'Process')
    }
    Write-Host "Testing disposable service at admin=$AdminUrl mock=$MockUrl. Suites reset its state."
    Invoke-Suite -Name 'python' -Directory (Join-Path $PSScriptRoot 'python') -Executable $commands['python'] -Arguments @('-m', 'pytest', '-p', 'no:cacheprovider', 'tests/test_client.py', 'tests/test_wire_contract.py', '-v')
    Invoke-Suite -Name 'node' -Directory (Join-Path $PSScriptRoot 'node') -Executable $commands[$npmCommand] -Arguments @('test')
    Invoke-Suite -Name 'go' -Directory (Join-Path $PSScriptRoot 'go') -Executable $commands['go'] -Arguments @('test', '-count=1', '-timeout=2m', '-v', './...')
    Invoke-Suite -Name 'java' -Directory (Join-Path $PSScriptRoot 'java') -Executable $commands[$mavenCommand] -Arguments @('-B', ('-Dmaven.repo.local=' + (Join-Path $CacheRoot 'm2')), 'test')
} finally {
    foreach ($key in $originalEnvironment.Keys) {
        [Environment]::SetEnvironmentVariable($key, $originalEnvironment[$key], 'Process')
    }
    $summary = [pscustomobject]@{
        adminUrl = $AdminUrl
        mockUrl = $MockUrl
        authenticated = -not [string]::IsNullOrEmpty($ApiKey)
        results = @($results.ToArray())
        passed = ($results.Count -eq 4 -and @($results | Where-Object { -not $_.passed }).Count -eq 0)
    }
    $summary | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $LogDirectory 'results.json') -Encoding utf8
    $results | Format-Table suite, passed, exitCode, durationSeconds
    Write-Host ('Results: ' + (Join-Path $LogDirectory 'results.json'))
}
if (-not $summary.passed) { exit 1 }
