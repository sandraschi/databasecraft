#Requires -Version 7.0
<#
.SYNOPSIS
    Build the Access test files for the Access import, with Access's own engine.

.DESCRIPTION
    Needs Windows with Microsoft Access or the Access Database Engine (ACE 16, 64-bit).
    Writes to crates\databasecraft-store\tests\fixtures\access:
      types.accdb     every column type, relationships, queries, attachment, multi-value,
                      calculated column, linked table, default values
      jet4.mdb        the same core tables in the Access 2000-2003 format
      password.accdb  encrypted, password "fixture"
      *.json          each table as Access reads it back (the reference for the tests)
    The tests compare our import with the JSON, so the expected values never come from
    the code under test.
#>
param([string]$OutDir = (Join-Path $PSScriptRoot '..\crates\databasecraft-store\tests\fixtures\access'))

$ErrorActionPreference = 'Stop'
$OutDir = (New-Item -ItemType Directory -Force -Path $OutDir).FullName
# The linked table stores this path inside the file, so it must not name a user.
$LinkDir = Join-Path $env:PUBLIC 'dbcraft-fixture'
New-Item -ItemType Directory -Force -Path $LinkDir | Out-Null

$Dao = New-Object -ComObject DAO.DBEngine.120
$Locale = ';LANGID=0x0409;CP=1252;COUNTRY=0'
$Inv = [Globalization.CultureInfo]::InvariantCulture

function New-File {
    param([string]$Path, [int]$Version, [string]$Extra = '')
    if (Test-Path -LiteralPath $Path) { Remove-Item -LiteralPath $Path }
    $Dao.Workspaces.Item(0).CreateDatabase($Path, "$Locale$Extra", $Version).Close()
}

function Invoke-Ddl {
    param([string]$Path, [string[]]$Sql, [string]$Password = '')
    $conn = New-Object -ComObject ADODB.Connection
    $conn.Open("Provider=Microsoft.ACE.OLEDB.16.0;Data Source=$Path;Jet OLEDB:Database Password=$Password")
    try { foreach ($s in $Sql) { [void]$conn.Execute($s) } } finally { $conn.Close() }
}

$CoreDdl = @(
    'CREATE TABLE Kunden (Code TEXT(8) NOT NULL CONSTRAINT PK_Kunden PRIMARY KEY, Firma TEXT(80) NOT NULL, Ort TEXT(40), Notiz MEMO)'
    'CREATE INDEX OrtIdx ON Kunden (Ort)'
    'CREATE TABLE Bestellungen (ID COUNTER CONSTRAINT PK_B PRIMARY KEY, KundenCode TEXT(8), Datum DATETIME, Betrag CURRENCY, Bezahlt BIT, Faktor SINGLE, Mass DOUBLE, Genau DECIMAL(18,4), Klein BYTE, Mittel SHORT, Gross LONG, Kennung GUID, Daten LONGBINARY, CONSTRAINT FK_BK FOREIGN KEY (KundenCode) REFERENCES Kunden (Code) ON UPDATE CASCADE ON DELETE SET NULL)'
    'CREATE UNIQUE INDEX KennungIdx ON Bestellungen (Kennung)'
    'CREATE TABLE [Order Items] (BestellID LONG, Pos SHORT, [Text "x"] TEXT(100), CONSTRAINT PK_OI PRIMARY KEY (BestellID, Pos), CONSTRAINT FK_OIB FOREIGN KEY (BestellID) REFERENCES Bestellungen (ID) ON DELETE CASCADE)'
    'CREATE TABLE Leer (a LONG, b TEXT(10))'
)

# PowerShell caches one setter type per call site; reflection takes any type.
function Set-FieldValue {
    param($Field, $Value)
    [void][System.__ComObject].InvokeMember('Value', [Reflection.BindingFlags]::SetProperty, $null, $Field, [object[]](, $Value))
}

function Add-Row {
    param($Db, [string]$Table, [hashtable]$Values)
    $rs = $Db.OpenRecordset($Table, 2)
    $rs.AddNew()
    foreach ($k in $Values.Keys) {
        try { Set-FieldValue $rs.Fields.Item($k) $Values[$k] } catch { throw "$Table.$k = $($Values[$k]): $($_.Exception.InnerException.Message)" }
    }
    $rs.Update()
    $rs.Close()
}

function Add-CoreData {
    param($Db)
    $long = ('Zeile mit Umlauten äöüß, 日本語 und Text. ' * 400)
    Add-Row $Db 'Kunden' @{ Code = 'GRAZ1'; Firma = 'Müller & Söhne'; Ort = 'Graz'; Notiz = $long }
    Add-Row $Db 'Kunden' @{ Code = 'WIEN1'; Firma = "O'Neil ""Bau"""; Ort = 'Wien'; Notiz = "Zeile 1`r`nZeile 2" }
    Add-Row $Db 'Kunden' @{ Code = 'TOKYO'; Firma = '東京商事 😀'; Notiz = 'kurz' }
    Add-Row $Db 'Kunden' @{ Code = 'WEG'; Firma = 'wird gelöscht' }
    $Db.Execute("DELETE FROM Kunden WHERE Code = 'WEG'")

    $blob = [byte[]](0..255 + 0, 0, 1)
    # The lower-case code is valid in Access, whose keys ignore case.
    Add-Row $Db 'Bestellungen' @{ KundenCode = 'graz1'; Datum = [datetime]'2024-02-29T13:45:10'; Betrag = (123456789.1234d); Bezahlt = $true; Faktor = [single]0.1; Mass = 0.1; Genau = (12345.6789d); Klein = [byte]255; Mittel = [int16]-32768; Gross = -2147483648; Kennung = '{guid {12345678-90AB-CDEF-1234-567890ABCDEF}}'; Daten = $blob }
    Add-Row $Db 'Bestellungen' @{ KundenCode = 'WIEN1'; Datum = [datetime]'2026-12-23'; Betrag = (-0.0001d); Bezahlt = $false; Faktor = [single]-3.4e38; Mass = 1.7976931348623157e308; Genau = (-0.0001d); Klein = [byte]0; Mittel = [int16]32767; Gross = 2147483647 }
    Add-Row $Db 'Bestellungen' @{ Datum = [datetime]'1815-06-18T11:30:00'; Betrag = (922337203685477.5807d) }
    Add-Row $Db 'Bestellungen' @{ KundenCode = 'TOKYO' }
    foreach ($i in 1..1500) {
        $Db.Execute("INSERT INTO [Order Items] (BestellID, Pos, [Text ""x""]) VALUES ($((($i - 1) % 4) + 1), $i, 'Artikel $i')")
    }
    $Db.Execute('DELETE FROM [Order Items] WHERE Pos BETWEEN 100 AND 120')
    [void]$Db.CreateQueryDef('Offene Bestellungen', 'SELECT b.ID, k.Firma, IIf(b.Bezahlt, "ja", "nein") AS Status FROM Bestellungen AS b INNER JOIN Kunden AS k ON b.KundenCode = k.Code WHERE b.Bezahlt = False;')
    [void]$Db.CreateQueryDef('Alte loeschen', 'DELETE * FROM Bestellungen WHERE Datum < #1/1/1900#;')
    # A relationship Access only notes, without enforcing it.
    $rel = $Db.CreateRelation('NurNotiz', 'Kunden', 'Leer', 2)
    $fld = $rel.CreateField('Code'); $fld.ForeignName = 'b'
    $rel.Fields.Append($fld)
    $Db.Relations.Append($rel)
}

function Format-Value {
    param($Value)
    if ($null -eq $Value -or $Value -is [DBNull]) { return $null }
    if ($Value -is [bool]) { return [int]$Value }
    if ($Value -is [datetime]) { return $Value.ToString('yyyy-MM-dd HH:mm:ss', $Inv) }
    if ($Value -is [byte[]]) { return 'hex:' + [Convert]::ToHexString($Value) }
    if ($Value -is [decimal]) { return 'dec:' + $Value.ToString($Inv) }
    if ($Value -is [single]) { return [double]::Parse($Value.ToString('R', $Inv), $Inv) }
    return $Value
}

function Export-Reference {
    param([string]$Path, [string]$Connect = '')
    $db = $Dao.OpenDatabase($Path, $false, $true, $Connect)
    $tables = [ordered]@{}
    foreach ($td in $db.TableDefs) {
        if ($td.Attributes -ne 0 -or $td.Connect) { continue }
        $rs = $db.OpenRecordset("SELECT * FROM [$($td.Name)]", 4)
        $names = @($rs.Fields | Where-Object { $_.Type -lt 101 } | ForEach-Object { $_.Name })
        $rows = [Collections.Generic.List[object]]::new()
        while (-not $rs.EOF) {
            $rows.Add(@($names | ForEach-Object { , (Format-Value $rs.Fields.Item($_).Value) }))
            $rs.MoveNext()
        }
        $rs.Close()
        $tables[$td.Name] = [ordered]@{ columns = $names; rows = $rows }
    }
    $db.Close()
    $json = $tables | ConvertTo-Json -Depth 6 -Compress
    [IO.File]::WriteAllText([IO.Path]::ChangeExtension($Path, '.json'), $json + "`n")
    "{0}: {1} tables" -f (Split-Path $Path -Leaf), $tables.Count
}

# --- jet4.mdb ---------------------------------------------------------------
$mdb = Join-Path $OutDir 'jet4.mdb'
New-File $mdb 64
Invoke-Ddl $mdb $CoreDdl
$db = $Dao.OpenDatabase($mdb); Add-CoreData $db; $db.Close()

# --- password.accdb ---------------------------------------------------------
$pwd1 = Join-Path $OutDir 'password.accdb'
New-File $pwd1 128 ';pwd=fixture'
Invoke-Ddl $pwd1 @('CREATE TABLE Geheim (ID COUNTER PRIMARY KEY, Wert TEXT(20))', "INSERT INTO Geheim (Wert) VALUES ('streng geheim')") 'fixture'

# --- types.accdb ------------------------------------------------------------
$backend = Join-Path $LinkDir 'backend.accdb'
New-File $backend 128
Invoke-Ddl $backend @('CREATE TABLE Lager (ID COUNTER PRIMARY KEY, Artikel TEXT(20))')

$acc = Join-Path $OutDir 'types.accdb'
New-File $acc 128
Invoke-Ddl $acc $CoreDdl
$db = $Dao.OpenDatabase($acc)
Add-CoreData $db

$td = $db.CreateTableDef('Extras')
$f = $td.CreateField('ID', 4); $f.Attributes = 16; $td.Fields.Append($f)
$f = $td.CreateField('Menge', 3); $f.DefaultValue = '5'; $td.Fields.Append($f)
$f = $td.CreateField('Land', 10, 30); $f.DefaultValue = '"Österreich"'; $f.Required = $true; $td.Fields.Append($f)
$f = $td.CreateField('Angelegt', 8); $f.DefaultValue = 'Now()'; $td.Fields.Append($f)
$f = $td.CreateField('Preis', 7); $f.ValidationRule = '>=0'; $td.Fields.Append($f)
$f = $td.CreateField('Summe', 7); $f.Expression = '[Menge]*[Preis]'; $td.Fields.Append($f)
$f = $td.CreateField('Anhang', 101); $td.Fields.Append($f)
$f = $td.CreateField('Tags', 109); $td.Fields.Append($f)
$ix = $td.CreateIndex('PrimaryKey'); $ix.Primary = $true; $ix.Fields.Append($ix.CreateField('ID')); $td.Indexes.Append($ix)
$db.TableDefs.Append($td)

$note = Join-Path $LinkDir 'notiz.txt'
[IO.File]::WriteAllText($note, "Anhang aus Access`n")
$rs = $db.OpenRecordset('Extras', 2)
foreach ($n in 1..3) {
    $rs.AddNew()
    $rs.Fields.Item('Menge').Value = [int16]$n
    $rs.Fields.Item('Preis').Value = [double]2.5
    if ($n -eq 1) {
        $att = $rs.Fields.Item('Anhang').Value
        $att.AddNew(); $att.Fields.Item('FileData').LoadFromFile($note); $att.Update(); $att.Close()
        $tags = $rs.Fields.Item('Tags').Value
        foreach ($t in 'rot', 'grün') { $tags.AddNew(); $tags.Fields.Item(0).Value = $t; $tags.Update() }
        $tags.Close()
    }
    $rs.Update()
}
$rs.Close()

$td = $db.CreateTableDef('Lager'); $td.Connect = ";DATABASE=$backend"; $td.SourceTableName = 'Lager'
$db.TableDefs.Append($td)
$db.Close()

foreach ($p in @($mdb, $acc)) {
    $tmp = "$p.tmp"
    if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp }
    $Dao.CompactDatabase($p, $tmp)
    Move-Item -LiteralPath $tmp -Destination $p -Force
    Export-Reference $p
}
Export-Reference $pwd1 'MS Access;PWD=fixture'
# The engine lets go of the linked file only when its COM objects are gone.
$db = $rs = $td = $f = $ix = $att = $tags = $null
[void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($Dao)
[GC]::Collect(); [GC]::WaitForPendingFinalizers()
Remove-Item -LiteralPath $LinkDir -Recurse -ErrorAction SilentlyContinue
if (Test-Path -LiteralPath $LinkDir) { "Left behind, still in use: $LinkDir" }
Get-ChildItem -LiteralPath $OutDir | Select-Object Name, Length | Format-Table -AutoSize
