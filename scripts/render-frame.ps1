# One frame from `examples/look` (x y fg bg bold glyph per line) to a PNG.
#
#   .\scripts\render-frame.ps1 -Frame $env:TEMP\koi-main.txt -Out $env:USERPROFILE\Downloads\oblak-koi.png
#
# Each line is one cell of the frame the renderer produced: its position, the colour of the glyph,
# the colour behind it, whether it is bold, and the glyph itself - which is the rest of the line, so
# a space and a multi-character symbol both survive. Nothing here decides what a cell is; it copies
# what the renderer said into pixels.
param(
    [Parameter(Mandatory = $true)][string]$Frame,
    [Parameter(Mandatory = $true)][string]$Out,
    [int]$CellW = 8,
    [int]$CellH = 16,
    [string]$Font = 'Consolas'
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

if (-not (Test-Path $Frame)) { throw "no frame at $Frame" }
$pattern = '^(\d+) (\d+) ([0-9a-fA-F]{6}) ([0-9a-fA-F]{6}) ([01]) ?(.*)$'
$cells = New-Object System.Collections.Generic.List[object]
$maxX = 0
$maxY = 0
foreach ($line in [System.IO.File]::ReadAllLines($Frame)) {
    if ($line.Trim() -eq '') { continue }
    $m = [regex]::Match($line, $pattern)
    if (-not $m.Success) { continue }
    $x = [int]$m.Groups[1].Value
    $y = [int]$m.Groups[2].Value
    $glyph = $m.Groups[6].Value
    if ($glyph -eq '') { $glyph = ' ' }
    $cells.Add([pscustomobject]@{
        x = $x; y = $y
        fg = $m.Groups[3].Value
        bg = $m.Groups[4].Value
        bold = $m.Groups[5].Value
        glyph = $glyph
    })
    if ($x -gt $maxX) { $maxX = $x }
    if ($y -gt $maxY) { $maxY = $y }
}
if ($cells.Count -eq 0) { throw "no cells in ${Frame}: is it a look frame and not something else" }

$w = ($maxX + 1) * $CellW
$h = ($maxY + 1) * $CellH
$bmp = New-Object System.Drawing.Bitmap($w, $h)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::SingleBitPerPixelGridFit
$size = [Math]::Max(8, $CellH - 3)
$plain = New-Object System.Drawing.Font($Font, $size, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
$heavy = New-Object System.Drawing.Font($Font, $size, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
$brush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::Black)

$painted = 0
foreach ($c in $cells) {
    $brush.Color = [System.Drawing.ColorTranslator]::FromHtml('#' + $c.bg)
    $g.FillRectangle($brush, ($c.x * $CellW), ($c.y * $CellH), $CellW, $CellH)
    if ($c.glyph -eq ' ' -or $c.glyph.Trim() -eq '') { continue }
    $brush.Color = [System.Drawing.ColorTranslator]::FromHtml('#' + $c.fg)
    $face = if ($c.bold -eq '1') { $heavy } else { $plain }
    try {
        $g.DrawString($c.glyph, $face, $brush, [single]($c.x * $CellW), [single]($c.y * $CellH))
        $painted++
    } catch {
        # one glyph the font cannot draw must not lose the frame
    }
}
$g.Dispose()
$dir = Split-Path -Parent $Out
if ($dir -and -not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir | Out-Null }
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
Write-Output ("{0}: {1}x{2} pixels, {3} cells, {4} glyphs drawn" -f $Out, $w, $h, $cells.Count, $painted)
