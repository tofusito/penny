import type { Category, Group } from "./contract";

/* Original flat objects, 96×96. `k` is the ink outline; fills are fixed so they read on any pocket. */
const k = { stroke: "#182338", strokeWidth: 3, strokeLinejoin: "round", strokeLinecap: "round" } as const;
const ART: Record<Category | "none" | "in", React.ReactNode> = {
  in: (
    <g {...k}>
      <path d="M10 54h18l8 12h24l8-12h18v26a6 6 0 01-6 6H16a6 6 0 01-6-6z" fill="#2FA77F" />
      <circle cx="48" cy="26" r="18" fill="#FFC94D" />
      <path d="M48 16v20M40 29l8 8 8-8" fill="none" strokeWidth="5" />
    </g>
  ),
  casa: (
    <g {...k}>
      <path d="M64 24V14h10v18" fill="#E8735A" />
      <path d="M20 44v40h56V44" fill="#FFF8EC" />
      <path d="M10 48L48 16l38 32" fill="#E8735A" />
      <circle cx="48" cy="48" r="9" fill="#7FB2F5" />
      <path d="M48 39v18M39 48h18" fill="none" />
      <path d="M40 84V66a8 8 0 0116 0v18" fill="#3F6FC4" />
    </g>
  ),
  fuera: (
    <g {...k}>
      <path d="M34 30c-7-7 5-10 0-18M50 30c-7-7 5-10 0-18" fill="none" />
      <path d="M58 40l24-28M66 42l22-20" fill="none" />
      <path d="M10 44h76c-2 22-16 34-38 34S12 66 10 44z" fill="#F0663F" />
      <path d="M16 44c4-12 16-8 18-4 4-10 20-10 24 0 6-8 20-4 22 4" fill="#FFD76A" />
      <path d="M36 78h24l-3 8H39z" fill="#FFF8EC" />
      <path d="M24 57c8 6 36 6 48 0" fill="none" stroke="#FFF8EC" />
    </g>
  ),
  tomar: (
    <g {...k}>
      <path d="M66 40h10a11 11 0 010 22H64" fill="none" strokeWidth="5" />
      <path d="M25 35h43v23a19 19 0 01-19 19h-5a19 19 0 01-19-19z" fill="#84D6D5" />
      <ellipse cx="46.5" cy="35" rx="21.5" ry="6" fill="#96512F" />
      <path d="M44 21c-6-4 5-7 0-13M57 22c-5-4 4-6 0-10" fill="none" />
      <path d="M14 77h66a13 13 0 01-13 9H27a13 13 0 01-13-9z" fill="#FFF8EC" />
    </g>
  ),
  super: (
    <g {...k}>
      <path d="M30 40c-4-14 4-22 12-16M44 38c-4-18 8-26 16-14" fill="#9DBB6A" />
      <path d="M58 40V20a7 7 0 0114 0v20" fill="#F2B56B" />
      <path d="M12 40h72l-8 42a6 6 0 01-6 5H26a6 6 0 01-6-5z" fill="#4FA85B" />
      <path d="M8 40h80" fill="none" strokeWidth="6" />
      <path d="M34 52l3 24M48 52v24M62 52l-3 24" fill="none" stroke="#FFF8EC" />
    </g>
  ),
  suscripciones: (
    <g {...k}>
      <rect x="14" y="20" width="68" height="64" rx="12" fill="#FFF8EC" />
      <path d="M14 40V32a12 12 0 0112-12h44a12 12 0 0112 12v8z" fill="#5B7BE8" />
      <path d="M32 12v14M64 12v14" fill="none" />
      <path d="M36 60a13 13 0 0123-6M61 64a13 13 0 01-23 7" fill="none" strokeWidth="5" />
      <path d="M61 46v9h-9M36 79v-9h9" fill="none" strokeWidth="5" />
    </g>
  ),
  moto: (
    <g {...k}>
      <circle cx="22" cy="68" r="14" fill="#FFF8EC" />
      <circle cx="74" cy="68" r="14" fill="#FFF8EC" />
      <circle cx="22" cy="68" r="4" fill="#182338" />
      <circle cx="74" cy="68" r="4" fill="#182338" />
      <path d="M24 58c2-14 14-18 28-14l8 6h6l-6-24h12" fill="none" strokeWidth="5" />
      <path d="M28 56c4-16 20-14 30-6l8 4-6 14H40c-2-8-6-12-12-12z" fill="#F0663F" />
      <path d="M22 42h24a6 6 0 010 10H28z" fill="#5B4A8A" />
      <circle cx="72" cy="28" r="6" fill="#FFD76A" />
    </g>
  ),
  ropa: (
    <g {...k}>
      <path d="M34 14c4 8 24 8 28 0l24 12-9 20-11-4v42H30V42l-11 4-9-20z" fill="#7FB2F5" />
      <path d="M34 14c4 8 24 8 28 0" fill="none" />
      <path d="M30 60h36M30 70h36" fill="none" stroke="#FFF8EC" />
    </g>
  ),
  tecnologia: (
    <g {...k}>
      <rect x="18" y="18" width="60" height="46" rx="7" fill="#5B4A8A" />
      <rect x="26" y="26" width="44" height="30" rx="3" fill="#DDF5FF" />
      <path d="M8 68h80v4a10 10 0 01-10 10H18A10 10 0 018 72z" fill="#FFF8EC" />
      <path d="M40 73h16" fill="none" />
      <path d="M36 48l12-14M48 48l8-9" fill="none" stroke="#7FB2F5" />
    </g>
  ),
  deporte: (
    <g {...k}>
      <path d="M26 48h44" fill="none" strokeWidth="9" />
      <rect x="14" y="24" width="14" height="48" rx="6" fill="#2FA77F" />
      <rect x="68" y="24" width="14" height="48" rx="6" fill="#2FA77F" />
      <rect x="5" y="34" width="9" height="28" rx="4" fill="#FFD76A" />
      <rect x="82" y="34" width="9" height="28" rx="4" fill="#FFD76A" />
    </g>
  ),
  cuidado: (
    <g {...k}>
      <path d="M42 30V16h22v8H52v6" fill="#FFF8EC" />
      <rect x="28" y="30" width="40" height="56" rx="14" fill="#F2679A" />
      <rect x="36" y="48" width="24" height="22" rx="6" fill="#FFF8EC" />
      <path d="M48 52c-9 9-5 15 0 15s9-6 0-15z" fill="#7FB2F5" />
      <path d="M76 14v1M82 24v1" fill="none" strokeWidth="6" />
    </g>
  ),
  regalos: (
    <g {...k}>
      <rect x="18" y="42" width="60" height="44" rx="6" fill="#9B6CF0" />
      <rect x="12" y="30" width="72" height="16" rx="5" fill="#B795F7" />
      <path d="M42 30h12v56H42z" fill="#FFD76A" />
      <path d="M48 30C30 32 24 12 34 11s14 11 14 19c0-8 4-20 14-19s4 21-14 19z" fill="#FFD76A" />
    </g>
  ),
  formacion: (
    <g {...k}>
      <path d="M26 46v22c10 12 34 12 44 0V46" fill="#5B4A8A" />
      <path d="M6 36l42-20 42 20-42 20z" fill="#7B66B8" />
      <path d="M76 43v26" fill="none" />
      <path d="M70 68h12l3 16H67z" fill="#FFD76A" />
      <circle cx="48" cy="36" r="4" fill="#FFD76A" />
    </g>
  ),
  mascota: (
    <g {...k}>
      <path d="M48 46c14 0 28 20 24 32-4 10-16 4-24 4s-20 6-24-4c-4-12 10-32 24-32z" fill="#C79461" />
      <ellipse cx="18" cy="42" rx="9" ry="12" fill="#C79461" transform="rotate(-24 18 42)" />
      <ellipse cx="36" cy="24" rx="9" ry="13" fill="#C79461" />
      <ellipse cx="60" cy="24" rx="9" ry="13" fill="#C79461" />
      <ellipse cx="78" cy="42" rx="9" ry="12" fill="#C79461" transform="rotate(24 78 42)" />
    </g>
  ),
  seguros: (
    <g {...k}>
      <path d="M48 8l34 12v24c0 22-14 36-34 44-20-8-34-22-34-44V20z" fill="#5B7BE8" />
      <path d="M48 18l25 9v17c0 16-10 27-25 34-15-7-25-18-25-34V27z" fill="#FFF8EC" />
      <path d="M35 48l10 10 18-20" fill="none" strokeWidth="7" />
    </g>
  ),
  transporte: (
    <g {...k}>
      <path d="M34 16L48 6l14 10" fill="none" />
      <rect x="20" y="16" width="56" height="64" rx="16" fill="#2FA77F" />
      <rect x="29" y="27" width="38" height="24" rx="6" fill="#DDF5FF" />
      <path d="M48 27v24" fill="none" />
      <circle cx="33" cy="66" r="5" fill="#FFD76A" />
      <circle cx="63" cy="66" r="5" fill="#FFD76A" />
      <path d="M32 80l-8 11M64 80l8 11" fill="none" />
    </g>
  ),
  ocio: (
    <g {...k}>
      <g transform="rotate(-12 48 52)">
        <path d="M10 34h76v13a7 7 0 000 14v13H10V61a7 7 0 000-14z" fill="#9B6CF0" />
        <path d="M64 36v6M64 50v6M64 64v6" fill="none" stroke="#FFF8EC" />
        <path d="M37 42l4 8 9 1-7 6 2 9-8-5-8 5 2-9-7-6 9-1z" fill="#FFD76A" />
      </g>
      <path d="M74 12v12M68 18h12" fill="none" />
    </g>
  ),
  compras: (
    <g {...k}>
      <path d="M34 34V24a14 14 0 0128 0v10" fill="none" />
      <path d="M20 30h56l6 56H14z" fill="#F2679A" />
      <path d="M34 34v6M62 34v6" fill="none" />
      <path d="M48 70c-18-11-12-24-4-22 2 0 4 2 4 4 0-2 2-4 4-4 8-2 14 11-4 22z" fill="#FFF8EC" />
    </g>
  ),
  salud: (
    <g {...k}>
      <rect x="28" y="12" width="40" height="14" rx="4" fill="#FFF8EC" />
      <path d="M24 34c0-5 4-8 10-8h28c6 0 10 3 10 8v44a8 8 0 01-8 8H32a8 8 0 01-8-8z" fill="#31A9B8" />
      <path d="M24 44h48v30H24z" fill="#FFF8EC" />
      <path d="M43 50h10v4h4v10h-4v4H43v-4h-4V54h4z" fill="#F0663F" />
    </g>
  ),
  viajes: (
    <g {...k}>
      <path d="M36 28V16h24v12" fill="none" />
      <rect x="12" y="28" width="72" height="54" rx="10" fill="#F5B82E" />
      <path d="M28 28v54M68 28v54" fill="none" />
      <circle cx="48" cy="50" r="10" fill="#7FB2F5" />
      <path d="M40 68l14-4 3 9-14 4z" fill="#F2679A" />
      <path d="M24 82v6M72 82v6" fill="none" />
    </g>
  ),
  credito: (
    <g {...k}>
      <rect x="8" y="20" width="76" height="52" rx="9" fill="#5B7BE8" />
      <path d="M8 34h76v11H8z" fill="#182338" />
      <path d="M18 58h18" fill="none" stroke="#FFF8EC" strokeWidth="5" />
      <circle cx="70" cy="68" r="18" fill="#2FA77F" />
      <path d="M61 68l6 7 12-13" fill="none" stroke="#FFF8EC" strokeWidth="6" />
    </g>
  ),
  otros: (
    <g {...k}>
      <rect x="30" y="12" width="36" height="14" rx="4" fill="#C79461" />
      <path d="M32 26c0 8-12 8-12 22v30a8 8 0 008 8h40a8 8 0 008-8V48c0-14-12-14-12-22z" fill="#DDF5FF" />
      <circle cx="38" cy="70" r="9" fill="#F5B82E" />
      <circle cx="57" cy="72" r="9" fill="#E8735A" />
      <circle cx="50" cy="55" r="9" fill="#9DBB6A" />
    </g>
  ),
  none: (
    <g {...k}>
      <path d="M46 12h32a6 6 0 016 6v32L46 88 8 50z" fill="#FFF8EC" />
      <circle cx="70" cy="26" r="5" fill="#182338" />
      <path d="M37 43c0-12 20-12 20 0 0 8-10 7-10 16" fill="none" strokeWidth="5" />
      <path d="M47 69v1" fill="none" strokeWidth="6" />
    </g>
  ),
};
export const Art = ({ of }: { of: Category | "none" | "in" }) => (
  <svg className="art" viewBox="0 0 96 96" aria-hidden="true" focusable="false">
    {ART[of]}
  </svg>
);

const GROUP: Record<Group, React.ReactNode> = {
  daily: (
    <g {...k}>
      <path d="M20 30l44-16 6 16" fill="#9DBB6A" />
      <rect x="10" y="30" width="76" height="54" rx="12" fill="#E8735A" />
      <path d="M86 46H64a11 11 0 000 22h22z" fill="#FFF8EC" />
      <circle cx="66" cy="57" r="4" fill="#182338" />
    </g>
  ),
  savings: (
    <g {...k}>
      <path d="M24 76l-2 12h12l4-8M62 80l4 8h12l-2-13" fill="#F2679A" />
      <ellipse cx="50" cy="55" rx="36" ry="28" fill="#F99BBB" />
      <path d="M26 34l-6-18 20 10" fill="#F99BBB" />
      <ellipse cx="80" cy="58" rx="10" ry="12" fill="#F2679A" />
      <path d="M42 36h18M14 52c-10-2-8-14 0-10" fill="none" />
      <circle cx="66" cy="45" r="3" fill="#182338" />
      <circle cx="51" cy="18" r="10" fill="#FFC94D" />
    </g>
  ),
  reserve: (
    <g {...k}>
      <rect x="22" y="10" width="52" height="40" rx="5" fill="#9DBB6A" />
      <circle cx="48" cy="28" r="9" fill="#FFF8EC" />
      <path d="M8 36h80v42a8 8 0 01-8 8H16a8 8 0 01-8-8z" fill="#F5B82E" />
      <path d="M8 38l40 28 40-28" fill="none" />
    </g>
  ),
  bills: (
    <g {...k}>
      <path d="M22 8h52v78l-9-6-8 6-9-6-9 6-8-6-9 6z" fill="#FFF8EC" />
      <path d="M34 26h28M34 40h28M34 54h14" fill="none" />
      <circle cx="66" cy="62" r="15" fill="#7FB2F5" />
      <path d="M59 62l5 5 9-10" fill="none" />
    </g>
  ),
  emergency: (
    <g {...k}>
      <path d="M48 46v30a9 9 0 01-18 0" fill="none" strokeWidth="6" />
      <path d="M8 50C10 26 27 12 48 12s38 14 40 38c-7-8-19-8-26 0-7-8-21-8-28 0-7-8-19-8-26 0z" fill="#31A9B8" />
      <path d="M34 50c0-22 6-38 14-38s14 16 14 38c-7-8-21-8-28 0z" fill="#FFF8EC" />
      <path d="M48 12V6" fill="none" />
    </g>
  ),
  investment: (
    <g {...k}>
      <path d="M48 62V36" fill="none" />
      <path d="M48 42C30 44 18 34 18 18c18-2 30 8 30 24z" fill="#2FA77F" />
      <path d="M48 36c0-18 12-28 30-26 0 18-12 28-30 26z" fill="#9DBB6A" />
      <path d="M24 62h48l-6 26H30z" fill="#E8735A" />
      <rect x="20" y="56" width="56" height="12" rx="4" fill="#F0663F" />
    </g>
  ),
};
export const GroupArt = ({ of }: { of: Group }) => (
  <svg className="art" viewBox="0 0 96 96" aria-hidden="true" focusable="false">
    {GROUP[of]}
  </svg>
);

export const Coin = () => (
  <svg className="art" viewBox="0 0 96 96" aria-hidden="true" focusable="false">
    <g {...k}>
      <circle cx="52" cy="48" r="38" fill="#C98A1B" />
      <circle cx="44" cy="48" r="38" fill="#FFC94D" />
      <circle cx="44" cy="48" r="28" fill="none" stroke="#C98A1B" />
      <path d="M56 35a16 16 0 100 26M24 44h22M24 53h20" fill="none" strokeWidth="6" />
    </g>
  </svg>
);

const PATH = {
  house: "M3 11l9-7 9 7M5 10v10h14V10M10 20v-6h4v6",
  review: "M4 5h16v14H4zM8 12l3 3 5-6",
  check: "M5 12l4 4L19 6",
  month: "M4 7a2 2 0 012-2h12a2 2 0 012 2v12a2 2 0 01-2 2H6a2 2 0 01-2-2zM4 10h16M8 3v4M16 3v4",
  settings: "M4 7h10M18 7h2M4 17h4M12 17h8M16 4v6M10 14v6",
  pay: "M6 3h12v18l-3-2-3 2-3-2-3 2zM9.500 8h5M9.500 12h5",
  year: "M4 20h16M7 20v-6M12 20V9M17 20V4",
  invest: "M4 17l5-5 4 3 7-8M15 7h5v5",
  safe: "M4 4h16v14H4zM7 18v3M17 18v3M12 8a3 3 0 100 6 3 3 0 000-6zM12 8V6.5M12 14v1.5",
  eye: "M2 12s4-7 10-7 10 7 10 7-4 7-10 7-10-7-10-7zM12 9a3 3 0 100 6 3 3 0 000-6z",
  eyeOff:
    "M4 4l16 16M9.5 5.4A9 9 0 0112 5c6 0 10 7 10 7a17 17 0 01-2.6 3.3M6.2 6.900C3.5 8.8 2 12 2 12s4 7 10 7a10 10 0 004.3-1M9.9 9.9a3 3 0 004.2 4.2",
  up: "M6 18L18 6M9 6h9v9",
  down: "M6 6l12 12M9 18h9V9",
  flat: "M5 12h14",
  plus: "M12 5v14M5 12h14",
  left: "M15 5l-7 7 7 7",
  right: "M9 5l7 7-7 7",
  close: "M6 6l12 12M18 6L6 18",
  back: "M9 5h11v14H9l-6-7zM12.500 9.500l4.500 5M17 9.500l-4.500 5",
  move: "M4 8h15M15 4l4 4-4 4M20 16H5M9 12l-4 4 4 4",
  search: "M11 4a7 7 0 100 14 7 7 0 000-14zM20 20l-4-4",
};
export const Icon = ({ of }: { of: keyof typeof PATH }) => (
  <svg className="ico" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
    <path d={PATH[of]} />
  </svg>
);
