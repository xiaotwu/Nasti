// Browser-preview library shaped like a signed-in YouTube account (decision D2):
// a few owned playlists plus public subscriptions. Public-domain works only; covers are
// generated gradients, so nothing here is personal data or third-party artwork.
import type { PlaylistColumn, TrackItem } from "../../../contracts/ipc-commands";

const palettes = [
  ["#1d3550", "#3b8c8a", "#0d1a2a"], ["#5a3d2b", "#c08a52", "#2a1c14"], ["#2d2a45", "#7a6fb0", "#14122a"],
  ["#23402f", "#6aa37a", "#0f1f16"], ["#4a2a32", "#b5677a", "#22131a"], ["#3d3d3a", "#a9a595", "#1c1c1a"],
  ["#173a46", "#4fa6b8", "#0a1c22"], ["#4b3b1c", "#d1aa55", "#21190a"],
];

function cover(seed: number): string {
  const [a, b, c] = palettes[seed % palettes.length];
  const angle = (seed * 47) % 360;
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120">
    <defs><linearGradient id="g" gradientTransform="rotate(${angle} .5 .5)">
      <stop offset="0" stop-color="${a}"/><stop offset=".55" stop-color="${b}"/><stop offset="1" stop-color="${c}"/>
    </linearGradient></defs>
    <rect width="120" height="120" fill="url(#g)"/>
    <circle cx="${30 + (seed * 13) % 60}" cy="${30 + (seed * 29) % 60}" r="${14 + seed % 18}" fill="#fff" opacity=".12"/>
  </svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

let serial = 0;
function track(title: string, artist: string, album: string, durationSec: number): TrackItem {
  serial += 1;
  return {
    videoId: `preview-${serial}`,
    entryId: `entry-${serial}`,
    title,
    artists: [{ name: artist }],
    album: { name: album },
    durationSec,
    thumbnailSquareUrl: cover(serial),
    isVaultDownloaded: serial % 5 === 0,
  };
}

function column(index: number, title: string, owner: string, editable: boolean, tracks: TrackItem[]): PlaylistColumn {
  return {
    playlistId: `preview-list-${index}`,
    columnIndex: index,
    codeName: `PL-${String(index + 1).padStart(2, "0")}`,
    title,
    subtitle: owner,
    isEditable: editable,
    tracks,
  };
}

const me = "Nasti Preview";

export const previewColumns: PlaylistColumn[] = [
  column(0, "夜航", me, true, [
    track("月光", "Claude Debussy", "贝加莫组曲", 302),
    track("降 E 大调夜曲 Op. 9 No. 2", "Frédéric Chopin", "三首夜曲", 270),
    track("裸体歌舞第一号", "Erik Satie", "裸体歌舞", 205),
    track("梦幻曲", "Robert Schumann", "童年情景", 168),
    track("G 弦上的咏叹调", "J. S. Bach", "第三号管弦乐组曲", 312),
    track("天鹅", "Camille Saint-Saëns", "动物狂欢节", 190),
  ]),
  column(1, "工作专注", me, true, [
    track("哥德堡变奏曲 · 咏叹调", "J. S. Bach", "哥德堡变奏曲", 245),
    track("C 大调前奏曲 BWV 846", "J. S. Bach", "平均律钢琴曲集 I", 141),
    track("第一号吉诺佩蒂", "Erik Satie", "吉诺佩蒂", 196),
    track("致爱丽丝", "Ludwig van Beethoven", "钢琴小品", 175),
  ]),
  column(2, "弦乐", me, true, [
    track("无伴奏大提琴组曲第一号 · 前奏曲", "J. S. Bach", "无伴奏大提琴组曲", 155),
    track("四季 · 春 I", "Antonio Vivaldi", "四季", 210),
    track("D 大调卡农", "Johann Pachelbel", "卡农与吉格", 296),
    track("弦乐小夜曲 · 第一乐章", "W. A. Mozart", "弦乐小夜曲", 348),
    track("沉思", "Jules Massenet", "泰伊斯", 290),
  ]),
  column(3, "古典入门", "Public Domain Classics", false, [
    track("欢乐颂", "Ludwig van Beethoven", "第九交响曲", 260),
    track("新世界 · 广板", "Antonín Dvořák", "第九交响曲", 720),
    track("春之声圆舞曲", "Johann Strauss II", "圆舞曲集", 470),
    track("匈牙利舞曲第五号", "Johannes Brahms", "匈牙利舞曲", 150),
    track("胡桃夹子 · 糖梅仙子之舞", "P. I. Tchaikovsky", "胡桃夹子", 112),
    track("土耳其进行曲", "W. A. Mozart", "A 大调钢琴奏鸣曲", 215),
    track("小步舞曲 G 大调", "Christian Petzold", "安娜·玛格达莱娜曲集", 98),
  ]),
  column(4, "钢琴独奏", "Open Piano Archive", false, [
    track("月光奏鸣曲 · 第一乐章", "Ludwig van Beethoven", "第十四号钢琴奏鸣曲", 360),
    track("幻想即兴曲", "Frédéric Chopin", "遗作", 300),
    track("爱之梦第三号", "Franz Liszt", "爱之梦", 280),
  ]),
  column(5, "Auld Lang Syne", "Folk Recordings Society", false, [
    track("友谊地久天长", "Traditional", "苏格兰民歌", 163),
    track("绿袖子", "Traditional", "英格兰民歌", 184),
  ]),
];

export const previewChannel = { channelId: "UC-preview", title: me };

// "Online" results for the browser preview: what a YouTube search can find beyond your library.
function video(title: string, artist: string, durationSec: number): TrackItem {
  return { ...track(title, artist, "", durationSec), album: null };
}

export const onlineSongs: TrackItem[] = [
  track("月光 · 钢琴独奏版", "Claude Debussy", "贝加莫组曲", 296),
  track("阿拉伯风格曲第一号", "Claude Debussy", "两首阿拉伯风格曲", 262),
  track("亚麻色头发的少女", "Claude Debussy", "前奏曲集 I", 152),
  track("梦", "Claude Debussy", "钢琴小品", 278),
  track("小步舞曲 BWV Anh. 114", "J. S. Bach", "安娜·玛格达莱娜曲集", 104),
  track("革命练习曲", "Frédéric Chopin", "练习曲 Op. 10", 160),
];

export const onlineVideos: TrackItem[] = [
  video("Clair de Lune（现场演奏）", "Open Concert Hall", 318),
  video("Debussy · Arabesque No. 1 Live", "Public Recital Series", 270),
  video("Bach Cello Suite No. 1 · 现场", "Open Concert Hall", 160),
];

export const onlinePlaylists: PlaylistColumn[] = [
  column(20, "德彪西钢琴作品集", "Public Domain Classics", false, [
    onlineSongs[0], onlineSongs[1], onlineSongs[2], onlineSongs[3],
    track("意象集 · 水中倒影", "Claude Debussy", "意象集 I", 330),
  ]),
  column(21, "巴赫入门 40 首", "Open Piano Archive", false, [
    onlineSongs[4],
    track("C 小调前奏曲 BWV 999", "J. S. Bach", "小前奏曲", 95),
    track("创意曲第一号", "J. S. Bach", "二部创意曲", 88),
  ]),
].map(list => ({ ...list, playlistId: `PLnastiPreviewList${list.columnIndex}` }));
