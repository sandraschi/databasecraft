# Builds crates/databasecraft-store/tests/fixtures/access/vba.accdb: one VBA module, one form.
#
# Needs an installed Microsoft Access (the other fixtures only need its engine, see
# make_access_fixtures.ps1). Access writes the Windows user into the Author property,
# so that is replaced and the file compacted, which drops the old text.
# Ends only the Access process it started.
$ErrorActionPreference = 'Stop'
$out = Join-Path $PSScriptRoot '..\crates\databasecraft-store\tests\fixtures\access\vba.accdb'
$dir = Join-Path ([IO.Path]::GetTempPath()) "dbcraft-vba-$([Guid]::NewGuid().ToString('N'))"
New-Item -ItemType Directory $dir | Out-Null
$raw = Join-Path $dir 'raw.accdb'
$compact = Join-Path $dir 'vba.accdb'
$module = Join-Path $dir 'mod.txt'
[Text.Encoding]::RegisterProvider([Text.CodePagesEncodingProvider]::Instance)
$source = @(
    'Option Compare Database'
    'Option Explicit'
    ''
    "' Mehrwertsteuer f$([char]252)r Betrag"
    'Public Function Brutto(Netto As Currency) As Currency'
    '    Brutto = Netto * 1.2'
    'End Function'
    ''
) -join "`r`n"
[IO.File]::WriteAllText($module, $source, [Text.Encoding]::GetEncoding(1252))

$before = @(Get-Process MSACCESS -ErrorAction SilentlyContinue | ForEach-Object Id)
$app = New-Object -ComObject Access.Application
$mine = @(Get-Process MSACCESS | Where-Object Id -notin $before | ForEach-Object Id)
try {
    $app.AutomationSecurity = 3
    $app.NewCurrentDatabase($raw)
    $app.LoadFromText(5, 'modPreise', $module)
    $form = $app.CreateForm().Name
    $app.DoCmd.Close(2, $form, 1)
    $info = $app.CurrentDb().Containers.Item('Databases').Documents.Item('SummaryInfo')
    $info.Properties.Item('Author').Value = 'fixture'
    $app.CloseCurrentDatabase()
    # The DAO objects above keep the file open until they are collected.
    $info = $null
    [GC]::Collect()
    [GC]::WaitForPendingFinalizers()
    Start-Sleep 1
    if (-not $app.CompactRepair($raw, $compact)) { throw 'compact failed' }
} finally {
    try { $app.Quit(2) } catch { Write-Warning "Access did not quit: $($_.Exception.Message)" }
    [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($app)
    Start-Sleep 2
    foreach ($procId in $mine) { Stop-Process -Id $procId -Force -ErrorAction SilentlyContinue }
}

$bytes = [IO.File]::ReadAllBytes($compact)
foreach ($enc in [Text.Encoding]::Latin1, [Text.Encoding]::Unicode) {
    foreach ($skip in 0, 1) {
        $text = $enc.GetString($bytes, $skip, $bytes.Length - $skip)
        foreach ($name in $env:USERNAME, $env:COMPUTERNAME) {
            if ($text.IndexOf($name, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
                throw "the file still contains '$name'"
            }
        }
    }
}
Copy-Item $compact $out -Force
Remove-Item $dir -Recurse -Force
Get-Item $out | Select-Object Name, Length
