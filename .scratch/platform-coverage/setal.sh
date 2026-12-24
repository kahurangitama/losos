# setal.sh MIN: from Home/asleep set the alarm MIN minutes ahead, stop at Power off
zsh $S/ph.sh key:end wait:1200 key:end wait:900 key:soft_l wait:1300 key:pound wait:1300 key:down wait:250 key:down wait:250 key:down wait:250 key:down wait:250 key:down wait:250 key:ok wait:900 key:down wait:400 key:ok wait:900 2>&1 | tail -1
T=$(date -v-80S -v+${1}M +%H%M); echo "alarm(phone) $T"
zsh $S/ph.sh key:${T[1]} wait:250 key:${T[2]} wait:300 key:right wait:300 key:${T[3]} wait:250 key:${T[4]} wait:400 shot key:ok wait:1200 key:end wait:1200 key:end wait:1000 key:up:1000 wait:900 key:down wait:300 key:down wait:300 key:down wait:300 key:down wait:500 shot 2>&1 | tail -1
$P $S/rtc.py | cut -c1-330; date +%T
