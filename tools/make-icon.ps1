# Generates data/icons/rswitcher.ico (blue circle with a white "R").
# Run once after changing the artwork; the .ico is committed.
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$out = Join-Path $PSScriptRoot "..\data\icons\rswitcher.ico"
New-Item -ItemType Directory -Force -Path (Split-Path $out) | Out-Null

$sizes = @(16, 24, 32, 48)
$images = @()
foreach ($size in $sizes) {
    $bmp = [System.Drawing.Bitmap]::new($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
    $g.Clear([System.Drawing.Color]::Transparent)

    $margin = [Math]::Max(0, [int]($size * 0.04))
    $rect = [System.Drawing.Rectangle]::new($margin, $margin, $size - 1 - 2 * $margin, $size - 1 - 2 * $margin)
    $brush = [System.Drawing.SolidBrush]::new([System.Drawing.Color]::FromArgb(255, 47, 111, 237))
    $g.FillEllipse($brush, $rect)
    $brush.Dispose()

    $fontSize = [float]($size * 0.58)
    $font = [System.Drawing.Font]::new("Segoe UI", $fontSize, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
    $format = [System.Drawing.StringFormat]::new()
    $format.Alignment = [System.Drawing.StringAlignment]::Center
    $format.LineAlignment = [System.Drawing.StringAlignment]::Center
    $g.DrawString("R", $font, [System.Drawing.Brushes]::White, [System.Drawing.RectangleF]::new(0, 0, $size, $size), $format)
    $font.Dispose()
    $format.Dispose()
    $g.Dispose()

    # 32bpp DIB: BITMAPINFOHEADER + bottom-up BGRA pixels + empty AND mask.
    $xor = [System.Collections.Generic.List[byte]]::new()
    for ($y = $size - 1; $y -ge 0; $y--) {
        for ($x = 0; $x -lt $size; $x++) {
            $c = $bmp.GetPixel($x, $y)
            $xor.Add($c.B); $xor.Add($c.G); $xor.Add($c.R); $xor.Add($c.A)
        }
    }
    $bmp.Dispose()

    $maskRow = [int]([Math]::Ceiling($size / 32.0) * 4)
    $mask = [byte[]]::new($maskRow * $size)

    $header = [System.IO.MemoryStream]::new()
    $headerWriter = [System.IO.BinaryWriter]::new($header)
    $headerWriter.Write([int]40)
    $headerWriter.Write([int]$size)
    $headerWriter.Write([int]($size * 2))
    $headerWriter.Write([int16]1)
    $headerWriter.Write([int16]32)
    $headerWriter.Write([int]0)
    $headerWriter.Write([int]$xor.Count)
    $headerWriter.Write([int]0)
    $headerWriter.Write([int]0)
    $headerWriter.Write([int]0)
    $headerWriter.Write([int]0)
    $headerWriter.Flush()

    $data = [System.Collections.Generic.List[byte]]::new()
    $data.AddRange([byte[]]$header.ToArray())
    $data.AddRange([byte[]]$xor.ToArray())
    $data.AddRange([byte[]]$mask)
    $images += ,([byte[]]$data.ToArray())

    $headerWriter.Dispose()
    $header.Dispose()
}

$stream = [System.IO.MemoryStream]::new()
$writer = [System.IO.BinaryWriter]::new($stream)
$writer.Write([int16]0)
$writer.Write([int16]1)
$writer.Write([int16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $size = $sizes[$i]
    $img = $images[$i]
    $dim = if ($size -ge 256) { 0 } else { $size }
    $writer.Write([byte]$dim)
    $writer.Write([byte]$dim)
    $writer.Write([byte]0)
    $writer.Write([byte]0)
    $writer.Write([int16]1)
    $writer.Write([int16]32)
    $writer.Write([int]$img.Length)
    $writer.Write([int]$offset)
    $offset += $img.Length
}
foreach ($img in $images) { $writer.Write($img) }
$writer.Flush()
[System.IO.File]::WriteAllBytes($out, [byte[]]$stream.ToArray())
$writer.Dispose()
$stream.Dispose()
"wrote $out"
