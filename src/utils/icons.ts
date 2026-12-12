import type { ColorPalette } from "@/types/workbench";

const segmenter = typeof Intl.Segmenter === "function"
  ? new Intl.Segmenter(undefined, { granularity: "grapheme" })
  : null;

export function projectIcon(value?: string): string {
  const text = value?.trim() || "📁";
  // 旧项目可能把名称的一部分存进了图标，显示时保留首个完整字符。
  if (segmenter) {
    for (const { segment } of segmenter.segment(text)) return segment;
  }
  return text.match(/^.(?:\p{Mark}|\p{Emoji_Modifier}|\u200d.)*/u)?.[0] || "📁";
}

export interface IconCategory {
  id: string;
  label: string;
  icons: string[];
}

export const ICON_CATEGORIES: IconCategory[] = [
  {
    id: "dev",
    label: "研发",
    icons: [
      "📁", "📂", "🧭", "🚀", "⛵", "💻",
      "🖥️", "⌨️", "🛠️", "⚙️", "🔧", "🔨",
      "📦", "🧱", "🏗️", "🔌", "🦀", "🐍",
      "🧰", "🔩", "🖱️", "💾", "💿", "🎮",
    ],
  },
  {
    id: "ai",
    label: "AI/数据",
    icons: [
      "🤖", "🧠", "⚡", "✨", "🔮", "🌌",
      "🛰️", "🔬", "📊", "🔢", "🧫", "🗄️",
      "🧮", "🕸️", "🔍", "💡", "🎯", "📡",
      "🧬", "⚛️", "🔭", "🧲", "💎", "🪐",
    ],
  },
  {
    id: "topic",
    label: "话题/设计",
    icons: [
      "💬", "🗨️", "📢", "📝", "📋", "📌",
      "📎", "🏷️", "🎨", "🎭", "🎬", "📱",
      "🌐", "🗺️", "📚", "📖", "🎓", "🧩",
      "📷", "🎵", "🎙️", "✏️", "📐", "🖌️",
    ],
  },
  {
    id: "ops",
    label: "运维/状态",
    icons: [
      "🛡️", "🔒", "🔑", "🐛", "🐞", "🚑",
      "🔥", "✅", "⚠️", "🚨", "⏱️", "⏰",
      "☁️", "🐳", "🐧", "🍎", "🧪", "🏆",
      "🚦", "🔔", "🧯", "🔋", "🔗", "🌍",
    ],
  },
  {
    id: "mood",
    label: "表情",
    icons: [
      "😀", "😄", "😂", "😊", "😇", "😍",
      "😎", "🤓", "🤔", "🫡", "🤩", "🥳",
      "😴", "😮", "😅", "😭", "😤", "🤯",
      "😈", "👻", "🤡", "🙈", "🥹", "🫠",
    ],
  },
  {
    id: "hands",
    label: "手势",
    icons: [
      "👍", "👎", "👏", "🙌", "🤝", "🙏",
      "💪", "✌️", "👌", "🫶", "👋", "🤞",
      "🤟", "👊", "✊", "🖐️", "👀", "👂",
      "👇", "👆", "👉", "👈", "✍️", "💅",
    ],
  },
  {
    id: "business",
    label: "办公",
    icons: [
      "💼", "🗂️", "🗃️", "📑", "📄", "📰",
      "📒", "📅", "📆", "🗓️", "⏳", "🕒",
      "📥", "📤", "✉️", "📬", "🖨️", "📠",
      "☎️", "📇", "🖊️", "🗒️", "🗑️", "📍",
    ],
  },
  {
    id: "finance",
    label: "金融投资",
    icons: [
      "📈", "📉", "💹", "🐂", "🐻", "🏦",
      "💰", "🪙", "💵", "💴", "💶", "💷",
      "💱", "💲", "💸", "🏧", "⚖️", "🏛️",
      "🏘️", "🏭", "🛢️", "⛏️", "🌾", "🧧",
    ],
  },
  {
    id: "shopping",
    label: "购物",
    icons: [
      "🛒", "🛍️", "🏪", "🏬", "💳", "🧾",
      "👛", "👜", "🎒", "👟", "👠", "👢",
      "👕", "👗", "🧥", "🧢", "🕶️", "⌚",
      "💍", "💄", "🧴", "🧸", "🚚", "🧺",
    ],
  },
  {
    id: "animals",
    label: "动物",
    icons: [
      "🐶", "🐱", "🐭", "🐹", "🐰", "🦊",
      "🦝", "🐼", "🐨", "🐯", "🦁", "🐮",
      "🐷", "🐸", "🐵", "🐔", "🦉", "🦄",
      "🐝", "🦋", "🐙", "🐬", "🦖", "🐢",
    ],
  },
  {
    id: "nature",
    label: "自然",
    icons: [
      "🌱", "🌿", "🍀", "🌵", "🌳", "🌴",
      "🍁", "🍄", "🌷", "🌹", "🌻", "🌸",
      "☀️", "🌙", "⭐", "🌈", "❄️", "🌊",
      "🌋", "🏔️", "🌅", "🌠", "💧", "🌪️",
    ],
  },
  {
    id: "food",
    label: "美食",
    icons: [
      "🍓", "🍇", "🍊", "🍋", "🍉", "🍑",
      "🍌", "🥑", "🥕", "🌽", "🥐", "🍞",
      "🍔", "🍟", "🍕", "🍜", "🍣", "🍱",
      "🍰", "🍩", "🍫", "☕", "🍵", "🧋",
    ],
  },
  {
    id: "travel",
    label: "旅行",
    icons: [
      "✈️", "🚁", "🚂", "🚄", "🚇", "🚌",
      "🚗", "🏎️", "🚲", "🛵", "🚢", "🛸",
      "🏠", "🏢", "🏰", "🗼", "🗽", "⛺",
      "🏝️", "🌉", "🎡", "🎢", "🧳", "🏕️",
    ],
  },
  {
    id: "fun",
    label: "文体",
    icons: [
      "⚽", "🏀", "🏈", "⚾", "🎾", "🏐",
      "🎱", "🏓", "🏸", "🛹", "🎿", "🏅",
      "🎲", "♟️", "🃏", "🎸", "🎹", "🎻",
      "🎧", "🎤", "🎪", "🎉", "🎁", "🎈",
    ],
  },
];

export interface ThemePaletteMeta {
  id: ColorPalette;
  name: string;
  swatch: string;
  desc: string;
}

export const THEME_PALETTES: ThemePaletteMeta[] = [
  {
    id: "ocean",
    name: "五月花海蓝",
    swatch: "#2573f0",
    desc: "清爽航海蓝与柔和海蓝石板",
  },
  {
    id: "emerald",
    name: "松林翡翠",
    swatch: "#10a37f",
    desc: "自然极客森林绿与温润苔石",
  },
  {
    id: "amber",
    name: "琥珀暖砂",
    swatch: "#d97706",
    desc: "温润羊皮纸暖白与柔和暖炭",
  },
  {
    id: "rose",
    name: "樱雾玫瑰",
    swatch: "#e14d77",
    desc: "灵动珊瑚玫瑰与暮色灰紫",
  },
  {
    id: "violet",
    name: "星云紫晶",
    swatch: "#7c4dff",
    desc: "现代创意紫罗兰与星云灰蓝",
  },
  {
    id: "graphite",
    name: "极简石墨",
    swatch: "#52627a",
    desc: "克制工业银灰与钛金石板",
  },
];
