# Gera os icones do launcher e o banner da TV a partir das artes em src-tauri/icons/android-source.
# Uso: .\scripts\android-icons.ps1
# Os vetores (monocromatico e notificacao) sao editados direto em res/drawable.
param([double]$SymbolScale = 0.70)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$repo = Split-Path -Parent $PSScriptRoot
$source = Join-Path $repo 'src-tauri\icons\android-source'
$res = Join-Path $repo 'src-tauri\gen\android\app\src\main\res'
$base = [System.Drawing.Color]::FromArgb(255, 11, 13, 18)  # o fundo escuro do tema (#0B0D12)

$foreground = [System.Drawing.Bitmap]::new((Join-Path $source 'ic_launcher_foreground.png'))
$background = [System.Drawing.Bitmap]::new((Join-Path $source 'ic_launcher_background.png'))
$banner = [System.Drawing.Bitmap]::new((Join-Path $source 'tv_banner.png'))

function New-Canvas([int]$width, [int]$height) {
    $bitmap = [System.Drawing.Bitmap]::new($width, $height, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.InterpolationMode = 'HighQualityBicubic'
    $graphics.PixelOffsetMode = 'HighQuality'
    $graphics.SmoothingMode = 'AntiAlias'
    return $bitmap, $graphics
}

# Desenha a imagem inteira no retangulo, sem a borda esmaecida que o redimensionamento cria.
function Add-Image($graphics, $image, [single]$x, [single]$y, [single]$width, [single]$height) {
    $attributes = [System.Drawing.Imaging.ImageAttributes]::new()
    $attributes.SetWrapMode([System.Drawing.Drawing2D.WrapMode]::TileFlipXY)
    $points = [System.Drawing.PointF[]]@(
        [System.Drawing.PointF]::new($x, $y),
        [System.Drawing.PointF]::new($x + $width, $y),
        [System.Drawing.PointF]::new($x, $y + $height))
    $graphics.DrawImage($image, $points, [System.Drawing.RectangleF]::new(0, 0, $image.Width, $image.Height), [System.Drawing.GraphicsUnit]::Pixel, $attributes)
    $attributes.Dispose()
}

function Save-Png($bitmap, $graphics, [string]$folder, [string]$name) {
    $graphics.Dispose()
    $directory = Join-Path $res $folder
    [System.IO.Directory]::CreateDirectory($directory) | Out-Null
    $bitmap.Save((Join-Path $directory $name), [System.Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
}

# As camadas do icone adaptativo tem 108 dp; o launcher mostra os 72 dp do meio.
$densities = @{ mdpi = 1.0; hdpi = 1.5; xhdpi = 2.0; xxhdpi = 3.0; xxxhdpi = 4.0 }
foreach ($density in $densities.GetEnumerator()) {
    $layer = [int](108 * $density.Value)
    $folder = "mipmap-$($density.Key)"

    $bitmap, $graphics = New-Canvas $layer $layer
    $graphics.Clear($base)
    Add-Image $graphics $background 0 0 $layer $layer
    Save-Png $bitmap $graphics $folder 'ic_launcher_background.png'

    $bitmap, $graphics = New-Canvas $layer $layer
    $size = $layer * $SymbolScale
    Add-Image $graphics $foreground (($layer - $size) / 2) (($layer - $size) / 2) $size $size
    Save-Png $bitmap $graphics $folder 'ic_launcher_foreground.png'

    # Android 7 nao tem icone adaptativo: o recorte e feito aqui.
    $icon = [int](48 * $density.Value)
    $full = [int]($icon * 108 / 72)
    $art, $artGraphics = New-Canvas $full $full
    $artGraphics.Clear($base)
    Add-Image $artGraphics $background 0 0 $full $full
    $size = $full * $SymbolScale
    Add-Image $artGraphics $foreground (($full - $size) / 2) (($full - $size) / 2) $size $size
    $artGraphics.Dispose()
    $offset = [int](($full - $icon) / 2)
    $middle = $art.Clone([System.Drawing.Rectangle]::new($offset, $offset, $icon, $icon), $art.PixelFormat)
    $brush = [System.Drawing.TextureBrush]::new($middle)

    $bitmap, $graphics = New-Canvas $icon $icon
    $corner = $icon * 0.44
    $path = [System.Drawing.Drawing2D.GraphicsPath]::new()
    $path.AddArc(0, 0, $corner, $corner, 180, 90)
    $path.AddArc($icon - $corner, 0, $corner, $corner, 270, 90)
    $path.AddArc($icon - $corner, $icon - $corner, $corner, $corner, 0, 90)
    $path.AddArc(0, $icon - $corner, $corner, $corner, 90, 90)
    $path.CloseFigure()
    $graphics.FillPath($brush, $path)
    Save-Png $bitmap $graphics $folder 'ic_launcher.png'

    $bitmap, $graphics = New-Canvas $icon $icon
    $graphics.FillEllipse($brush, 0, 0, $icon, $icon)
    Save-Png $bitmap $graphics $folder 'ic_launcher_round.png'

    $brush.Dispose(); $middle.Dispose(); $art.Dispose()
}

# O banner da TV tem 320 x 180 dp.
foreach ($density in @{ xhdpi = 1.0; xxhdpi = 1.5; xxxhdpi = 2.0 }.GetEnumerator()) {
    $width = [int](320 * $density.Value); $height = [int](180 * $density.Value)
    $bitmap, $graphics = New-Canvas $width $height
    $graphics.Clear($base)
    Add-Image $graphics $banner 0 0 $width $height
    Save-Png $bitmap $graphics "drawable-$($density.Key)" 'tv_banner.png'
}

$foreground.Dispose(); $background.Dispose(); $banner.Dispose()
"Icones e banner gerados em $res"
