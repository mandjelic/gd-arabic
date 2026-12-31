# SPDX-License-Identifier: GPL-3.0-or-later
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', ($env:GDA_MODE -ne 'plan'))
$raw = [string]$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
$kind = [Microsoft.Win32.RegistryValueKind]::ExpandString
if ($key.GetValueNames() -contains 'Path') { $kind = $key.GetValueKind('Path') }
function Normalize-Directory([string]$dir) {
    [Environment]::ExpandEnvironmentVariables($dir.Trim().Trim('"')).TrimEnd('\').Replace('/', '\')
}
$dirs = $env:GDA_DIRS | ConvertFrom-Json
$next = $raw
if ($env:GDA_MODE -eq 'remove') {
    foreach ($dir in $dirs) {
        $parts = [Collections.Generic.List[string]]::new()
        $parts.AddRange([string[]]($next -split ';'))
        $index = $parts.LastIndexOf($dir)
        if ($index -ge 0) { $parts.RemoveAt($index) }
        $next = $parts -join ';'
    }
} else {
    $known = @(($raw + ';' + [Environment]::GetEnvironmentVariable('Path','Machine')) -split ';' | ForEach-Object { Normalize-Directory $_ })
    foreach ($dir in $dirs) {
        if ($known -contains (Normalize-Directory $dir)) { continue }
        $known += (Normalize-Directory $dir)
        if ($env:GDA_MODE -eq 'plan') { Write-Output $dir; continue }
        if ($next) { $next += ';' }
        $next += $dir
    }
}
if ($next -cne $raw) {
    Add-Type -Namespace Gda -Name Notify -MemberDefinition '
        [System.Runtime.InteropServices.DllImport("user32.dll", CharSet=System.Runtime.InteropServices.CharSet.Unicode)]
        public static extern System.IntPtr SendMessageTimeout(System.IntPtr h, uint m, System.IntPtr w, string text, uint flags, uint timeout, out System.IntPtr result);'
    $key.SetValue('Path', $next, $kind)
    $result = [IntPtr]::Zero
    [void][Gda.Notify]::SendMessageTimeout([IntPtr]65535, 26, [IntPtr]::Zero, 'Environment', 2, 2000, [ref]$result)
}
$key.Close()
