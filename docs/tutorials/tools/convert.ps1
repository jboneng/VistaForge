# Turn the raw screenshots and renders into the tutorials' WebP pictures.
$ErrorActionPreference = "Stop"
$env:Path = [Environment]::GetEnvironmentVariable('Path','Machine') + ';' + [Environment]::GetEnvironmentVariable('Path','User')
$work = Join-Path ([IO.Path]::GetTempPath()) "vista-forge-tutorial"
$raw = Join-Path $work "raw"
$ren = Join-Path $work "renders"
$dst = Join-Path $PSScriptRoot "..\images"
New-Item -ItemType Directory -Force $dst | Out-Null

function Shot([string]$src, [string]$name, [string]$crop = "", [int]$width = 1280) {
  # crop is "w:h:x:y" in the 2560x1600 screenshot
  $vf = if ($crop) { "crop=$crop,scale='min($width,iw)':-2" } else { "scale=$($width):-2" }
  ffmpeg -v error -y -i "$raw\$src.png" -vf $vf -c:v libwebp -quality 82 "$dst\$name.webp"
}
function Still([string]$src, [string]$name) {
  ffmpeg -v error -y -i "$ren\$src" -c:v libwebp -quality 88 "$dst\$name.webp"
}
function Pair([string]$a, [string]$b, [string]$name) {
  ffmpeg -v error -y -i "$ren\$a" -i "$ren\$b" -filter_complex "[0][1]hstack,drawbox=x=iw/2-2:y=0:w=4:h=ih:color=white@0.9:t=fill" -c:v libwebp -quality 85 "$dst\$name.webp"
}
function Moving([string]$src, [string]$name) {
  ffmpeg -v error -y -i "$ren\$src" -c:v libwebp -loop 0 -quality 75 -compression_level 6 "$dst\$name.webp"
}

# screenshots: name, output, crop
$shots = Import-Csv (Join-Path $PSScriptRoot "shots.csv")
foreach ($s in $shots) { Shot $s.src $s.name $s.crop }

# the studio overview, with numbered badges for tutorial 1's table
$font = "C\:/Windows/Fonts/arialbd.ttf"
$badges = @((800, 2), (880, 46), (2330, 212), (222, 470), (1250, 400), (2448, 590), (1900, 1538))
$draw = @()
for ($k = 0; $k -lt $badges.Count; $k++) {
  $x, $y = $badges[$k]
  $draw += "drawbox=x=$($x):y=$($y):w=44:h=44:color=0xD61E1A:t=fill"
  $draw += "drawtext=fontfile='$font':text='$($k + 1)':x=$($x + 13):y=$($y + 7):fontsize=32:fontcolor=white"
}
ffmpeg -v error -y -i "$raw\tut1-studio.png" -vf "$($draw -join ','),scale=1280:-2" -c:v libwebp -quality 85 "$dst\01-studio.webp"

# results
Still "02-result.png" "02-result"
Still "05-result.png" "05-result"
Still "06-materials.png" "06-materials"
Moving "03-result.gif" "03-result"
Moving "04-result.gif" "04-result"
Pair "07-shadows-hard.png" "07-shadows-soft.png" "07-shadows"
Pair "07-gi-off.png" "07-gi-on.png" "07-gi"
Pair "07-caustics-off.png" "07-caustics-on.png" "07-caustics"
Pair "07-dof-off.png" "07-dof-on.png" "07-dof"
Pair "07-blur-off.png" "07-blur-on.png" "07-blur"
# anti-aliasing: the same corner of both, enlarged 3x with square pixels so the steps show
ffmpeg -v error -y -i "$ren\07-aa-off.png" -i "$ren\07-aa-on.png" -filter_complex "[0]crop=210:140:80:150,scale=630:420:flags=neighbor[a];[1]crop=210:140:80:150,scale=630:420:flags=neighbor[b];[a][b]hstack,drawbox=x=iw/2-2:y=0:w=4:h=ih:color=white@0.9:t=fill" -c:v libwebp -quality 88 "$dst\07-aa.webp"

# 10 to 13: the advanced tutorials
Still "10-result.png" "10-result"
Pair "10-gradient.png" "10-layers.png" "10-layers"
Pair "10-mapping-top.png" "10-mapping-three.png" "10-mapping"
# the four presets on the same massif, two by two
ffmpeg -v error -y -i "$ren\10-preset-highlands.png" -i "$ren\10-preset-desert-canyon.png" -i "$ren\10-preset-volcanic.png" -i "$ren\10-preset-arctic.png" -filter_complex "xstack=inputs=4:layout=0_0|w0_0|0_h0|w0_h0,drawbox=x=iw/2-2:y=0:w=4:h=ih:color=white@0.9:t=fill,drawbox=x=0:y=ih/2-2:w=iw:h=4:color=white@0.9:t=fill" -c:v libwebp -quality 85 "$dst\10-presets.webp"
Still "11-result.png" "11-result"
Pair "12-sun-bright.png" "12-sun-gradient.png" "12-suns"
Still "12-cloudsea.png" "12-cloudsea"
Pair "13-classic.png" "13-path.png" "13-path"
# denoising: the same corner of both, enlarged 2x so the grain shows
ffmpeg -v error -y -i "$ren\13-noisy.png" -i "$ren\13-denoised.png" -filter_complex "[0]crop=320:200:20:170,scale=640:400:flags=neighbor[a];[1]crop=320:200:20:170,scale=640:400:flags=neighbor[b];[a][b]hstack,drawbox=x=iw/2-2:y=0:w=4:h=ih:color=white@0.9:t=fill" -c:v libwebp -quality 88 "$dst\13-denoise.webp"
Get-ChildItem $dst | Measure-Object -Property Length -Sum | ForEach-Object { "{0} files, {1:N1} MB" -f $_.Count, ($_.Sum / 1MB) }
