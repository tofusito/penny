/* The twelve recurring things of a home: names, colours and line icons from the approved design. */
import type { CSSProperties } from "react";
import type { HouseKey } from "../../contract";

type Art = { name: string; c: string; d: string; fill: string; paint: string; line: string; flame?: boolean };
export const ITEM: Record<HouseKey, Art> = {
  mortgage: {
    name: "Hipoteca",
    c: "#c3dbff",
    d: "#5b8def",
    paint: "#5b8def",
    fill: "M14 8h20v33H14z",
    line: "M14 41V8h20v33M6 41h36M29 25h.1M19 14h10v6H19z",
  },
  food: {
    name: "Comida",
    c: "#cdebc0",
    d: "#6fbf69",
    paint: "#6fc36b",
    fill: "M7 20h34l-4 20H11z",
    line: "M7 20h34l-4 20H11zM15 20l7-12M33 20 26 8M18 27v7M24 27v7M30 27v7",
  },
  instalments: {
    name: "Plazos",
    c: "#ffc9da",
    d: "#ea84a6",
    paint: "#ec8fae",
    fill: "M5 24h38v13H5z",
    line: "M10 24v-9a4 4 0 0 1 4-4h20a4 4 0 0 1 4 4v9M5 24a4 4 0 0 1 8 0v5h22v-5a4 4 0 0 1 8 0v13H5zM10 37v4M38 37v4M24 11v18",
  },
  community: {
    name: "Comunidad",
    c: "#e2cfff",
    d: "#ad8ff0",
    paint: "#b59af0",
    fill: "M12 7h24v34H12z",
    line: "M12 41V7h24v34M6 41h36M18 14h4M26 14h4M18 21h4M26 21h4M21 41V30h6v11",
  },
  power: {
    name: "Luz",
    c: "#ffe69a",
    d: "#f5b92e",
    paint: "#ffc94d",
    fill: "M14 22 18 7h12l4 15z",
    line: "M14 22 18 7h12l4 15zM24 22v18M16 41h16M29 22v6",
  },
  gas: {
    name: "Gas",
    c: "#ffd5ae",
    d: "#fb8d4f",
    paint: "#ff8a4c",
    flame: true,
    fill: "M24 38c-6 0-8-4-7-8 1-3 4-4 5-9 5 3 10 7 9 12 0 3-3 5-7 5z",
    line: "M11 5h26v38H11zM17 11h.1M23 11h8M24 38c-6 0-8-4-7-8 1-3 4-4 5-9 5 3 10 7 9 12 0 3-3 5-7 5z",
  },
  internet: {
    name: "Internet",
    c: "#cfd6ff",
    d: "#8fa2f5",
    paint: "#7fa0f0",
    fill: "M6 28h36v12H6z",
    line: "M6 28h36v12H6zM12 34h.1M18 34h.1M24 28v-8M16 15a11 11 0 0 1 16 0M11 10a18 18 0 0 1 26 0",
  },
  gym: {
    name: "Gimnasio",
    c: "#d5dfec",
    d: "#7d94b5",
    paint: "#9fb4cc",
    fill: "M10 14h7v20h-7zM31 14h7v20h-7z",
    line: "M10 14h7v20h-7zM31 14h7v20h-7zM17 24h14M5 19v10M43 19v10",
  },
  water: {
    name: "Agua",
    c: "#cbe8ff",
    d: "#58b7e8",
    paint: "#58b7e8",
    fill: "M5 26q3-3 6 0t6 0 6 0 6 0 6 0 7 0v6a8 8 0 0 1-8 8H13a8 8 0 0 1-8-8z",
    line: "M4 24h40M6 24v8a8 8 0 0 0 8 8h20a8 8 0 0 0 8-8v-8M13 40v3M35 40v3M34 24V11a4 4 0 0 1 8 0",
  },
  insurance: {
    name: "Seguro",
    c: "#ffcfc2",
    d: "#ff9a76",
    paint: "#ff9a76",
    fill: "M6 25a18 17 0 0 1 36 0z",
    line: "M6 25a18 17 0 0 1 36 0zM24 8V5M24 25v14a4 4 0 0 0 8 0M18 25c0-9 3-15 6-17 3 2 6 8 6 17",
  },
  property_tax: {
    name: "IBI",
    c: "#d3e0ea",
    d: "#7f9db3",
    paint: "#ffc94d",
    fill: "M8 12h32v18H8z",
    line: "M14 12h20a6 6 0 0 1 6 6v12H8V18a6 6 0 0 1 12 0v12M24 30v13M30 18h5v5",
  },
  waste: {
    name: "Residuos",
    c: "#c4f0da",
    d: "#5dbb8c",
    paint: "#7cc9a2",
    fill: "M11 16h26l-3 26H14z",
    line: "M8 16h32M11 16l3 26h20l3-26M19 16v-5h10v5M20 23l1 12M28 23l-1 12",
  },
};
/** Contract order. */
export const KEYS = Object.keys(ITEM) as HouseKey[];

export const tint = (key: HouseKey) => ({ "--c": ITEM[key].c, "--d": ITEM[key].d }) as CSSProperties;

export function HouseIcon({ of }: { of: HouseKey }) {
  const a = ITEM[of];
  return (
    <svg className="h-icon" viewBox="0 0 48 48" aria-hidden="true" focusable="false">
      <path className={a.flame ? "h-fill h-flame" : "h-fill"} d={a.fill} fill={a.paint} stroke="none" />
      <path d={a.line} />
    </svg>
  );
}

export const Tile = ({ of }: { of: HouseKey }) => (
  <span className="h-tile on" style={tint(of)}>
    <HouseIcon of={of} />
  </span>
);
