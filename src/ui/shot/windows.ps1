# :shot on Windows: reads the runs tvim wrote, sets them in the first monospaced font Windows
# has, draws them on a rounded card at twice the size for sharp screens, and puts the picture
# on the clipboard. Kept to ASCII, as Windows PowerShell reads a script without a byte-order
# mark in the old code page.
param([string]$Runs, [string]$Card, [string]$Text)
$ErrorActionPreference = 'Stop'
trap { [Console]::Error.WriteLine($_.Exception.Message); exit 1 }
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms

$Size = 14; $Pad = 28; $Scale = 2; $Lead = 1.3; $Radius = 14

$brushes = @{}
function BrushFor([string]$hex) {
  if (-not $hex) { $hex = $Text }
  if (-not $brushes.ContainsKey($hex)) {
    $n = [Convert]::ToInt32($hex, 16)
    $color = [Drawing.Color]::FromArgb(255, ($n -shr 16) -band 255, ($n -shr 8) -band 255, $n -band 255)
    $brushes[$hex] = New-Object Drawing.SolidBrush $color
  }
  $brushes[$hex]
}

$installed = (New-Object Drawing.Text.InstalledFontCollection).Families | ForEach-Object { $_.Name }
$family = 'Courier New'
foreach ($name in 'JetBrains Mono', 'Cascadia Mono', 'Consolas') {
  if ($installed -contains $name) { $family = $name; break }
}
$familyObj = New-Object Drawing.FontFamily $family

# a look's font: bold, italic and underline as the font has them, dropping any it doesn't
$fonts = @{}
function FontFor([string]$look) {
  if (-not $fonts.ContainsKey($look)) {
    $style = [Drawing.FontStyle]::Regular
    if ($look.Contains('b') -and $familyObj.IsStyleAvailable([Drawing.FontStyle]::Bold)) {
      $style = $style -bor [Drawing.FontStyle]::Bold
    }
    if ($look.Contains('i') -and $familyObj.IsStyleAvailable($style -bor [Drawing.FontStyle]::Italic)) {
      $style = $style -bor [Drawing.FontStyle]::Italic
    }
    if ($look.Contains('u')) { $style = $style -bor [Drawing.FontStyle]::Underline }
    $fonts[$look] = New-Object Drawing.Font($familyObj, [single]($Size * $Scale), $style, [Drawing.GraphicsUnit]::Pixel)
  }
  $fonts[$look]
}

# typographic, so a run is as wide as its letters, spaces at the end included
$format = [Drawing.StringFormat]([Drawing.StringFormat]::GenericTypographic.Clone())
$format.FormatFlags = $format.FormatFlags -bor [Drawing.StringFormatFlags]::MeasureTrailingSpaces -bor [Drawing.StringFormatFlags]::NoWrap

function Prepare([Drawing.Graphics]$g) {
  $g.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::AntiAlias
  $g.TextRenderingHint = [Drawing.Text.TextRenderingHint]::AntiAliasGridFit
}

# where each run goes, measured on a scrap of a picture first to know the card's size
$spec = [IO.File]::ReadAllText($Runs, [Text.Encoding]::UTF8)
$lines = $spec.Split([char]10)
$scrap = New-Object Drawing.Bitmap 1, 1
$g = [Drawing.Graphics]::FromImage($scrap)
Prepare $g
$origin = New-Object Drawing.PointF 0, 0
$placed = New-Object Collections.Generic.List[object]
$width = 0.0
for ($i = 0; $i -lt $lines.Length; $i++) {
  $x = 0.0
  foreach ($run in $lines[$i].Split([char]0x1e)) {
    if ($run.Length -eq 0) { continue }
    $parts = $run.Split([char]0x1f)
    $font = FontFor $parts[1]
    $placed.Add(@($x, $i, $parts[2], (BrushFor $parts[0]), $font))
    $x += $g.MeasureString($parts[2], $font, $origin, $format).Width
  }
  if ($x -gt $width) { $width = $x }
}
$lineHeight = $Size * $Scale * $Lead
$offset = ($lineHeight - (FontFor '').GetHeight($g)) / 2
$g.Dispose()
$scrap.Dispose()

$margin = $Pad * $Scale
$w = [int][Math]::Ceiling($width) + $margin * 2
$h = [int][Math]::Ceiling($lines.Length * $lineHeight) + $margin * 2
$picture = New-Object Drawing.Bitmap $w, $h, ([Drawing.Imaging.PixelFormat]::Format32bppArgb)
$g = [Drawing.Graphics]::FromImage($picture)
Prepare $g
$rgb = $Card.Split(' ') | ForEach-Object { [int]$_ }
$d = $Radius * $Scale * 2
$path = New-Object Drawing.Drawing2D.GraphicsPath
$path.AddArc(0, 0, $d, $d, 180, 90)
$path.AddArc($w - $d, 0, $d, $d, 270, 90)
$path.AddArc($w - $d, $h - $d, $d, $d, 0, 90)
$path.AddArc(0, $h - $d, $d, $d, 90, 90)
$path.CloseFigure()
$g.FillPath((New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(255, $rgb[0], $rgb[1], $rgb[2]))), $path)
foreach ($p in $placed) {
  $g.DrawString($p[2], $p[4], $p[3], [single]($margin + $p[0]), [single]($margin + $p[1] * $lineHeight + $offset), $format)
}
$g.Dispose()

# a PNG, which keeps the rounded corners clear, for whatever reads one (browsers, chat apps),
# and the picture on white for whatever only reads a bitmap, which would turn them black
$png = New-Object IO.MemoryStream
$picture.Save($png, [Drawing.Imaging.ImageFormat]::Png)
$flat = New-Object Drawing.Bitmap $w, $h
$g = [Drawing.Graphics]::FromImage($flat)
$g.Clear([Drawing.Color]::White)
$g.DrawImage($picture, 0, 0, $w, $h)
$g.Dispose()
$data = New-Object Windows.Forms.DataObject
$data.SetData('PNG', $false, $png)
$data.SetImage($flat)
# kept on the clipboard after PowerShell exits, trying again while another app holds it
[Windows.Forms.Clipboard]::SetDataObject($data, $true, 10, 100)
