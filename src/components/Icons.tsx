/** Small stroke icons. 16px grid, `currentColor`, no icon-font dependency. */
import type { SVGProps } from "react";

type IconProps = SVGProps<SVGSVGElement> & { size?: number };

function Svg({ size = 16, children, ...rest }: IconProps & { children: React.ReactNode }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.4}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      {...rest}
    >
      {children}
    </svg>
  );
}

export const IconPlug = (props: IconProps) => (
  <Svg {...props}>
    <path d="M6 2v3M10 2v3" />
    <path d="M4 5h8v2a4 4 0 0 1-4 4 4 4 0 0 1-4-4V5Z" />
    <path d="M8 11v3" />
  </Svg>
);

export const IconLayers = (props: IconProps) => (
  <Svg {...props}>
    <path d="M8 2 2 5l6 3 6-3-6-3Z" />
    <path d="m2 8 6 3 6-3" />
    <path d="m2 11 6 3 6-3" />
  </Svg>
);

export const IconWindows = (props: IconProps) => (
  <Svg {...props}>
    <rect x="2" y="3" width="8" height="6" rx="1" />
    <path d="M6 12h6a2 2 0 0 0 2-2V6" />
  </Svg>
);

export const IconBox = (props: IconProps) => (
  <Svg {...props}>
    <path d="M8 2 3 4.5v7L8 14l5-2.5v-7L8 2Z" />
    <path d="M3 4.5 8 7l5-2.5M8 7v7" />
  </Svg>
);

export const IconSliders = (props: IconProps) => (
  <Svg {...props}>
    <path d="M3 4h10M3 8h10M3 12h10" />
    <circle cx="6" cy="4" r="1.4" fill="currentColor" stroke="none" />
    <circle cx="10" cy="8" r="1.4" fill="currentColor" stroke="none" />
    <circle cx="7" cy="12" r="1.4" fill="currentColor" stroke="none" />
  </Svg>
);

export const IconSearch = (props: IconProps) => (
  <Svg {...props}>
    <circle cx="7" cy="7" r="4" />
    <path d="m10 10 4 4" />
  </Svg>
);

export const IconPlus = (props: IconProps) => (
  <Svg {...props}>
    <path d="M8 3v10M3 8h10" />
  </Svg>
);

export const IconStar = ({ filled, ...props }: IconProps & { filled?: boolean }) => (
  <Svg {...props} fill={filled ? "currentColor" : "none"}>
    <path d="m8 2.5 1.7 3.6 3.8.5-2.8 2.7.7 3.9L8 11.4l-3.4 1.8.7-3.9L2.5 6.6l3.8-.5L8 2.5Z" />
  </Svg>
);

export const IconPlay = (props: IconProps) => (
  <Svg {...props}>
    <path d="M5 3.5v9l7-4.5-7-4.5Z" />
  </Svg>
);

export const IconStop = (props: IconProps) => (
  <Svg {...props}>
    <rect x="4" y="4" width="8" height="8" rx="1" />
  </Svg>
);

export const IconRefresh = (props: IconProps) => (
  <Svg {...props}>
    <path d="M13 8a5 5 0 1 1-1.6-3.7" />
    <path d="M13 2.5V5h-2.5" />
  </Svg>
);

export const IconClose = (props: IconProps) => (
  <Svg {...props}>
    <path d="m4 4 8 8M12 4l-8 8" />
  </Svg>
);

export const IconTerminal = (props: IconProps) => (
  <Svg {...props}>
    <rect x="2" y="3" width="12" height="10" rx="1.2" />
    <path d="m4.5 6.5 2 1.5-2 1.5M8.5 10h3" />
  </Svg>
);

export const IconFolder = (props: IconProps) => (
  <Svg {...props}>
    <path d="M2 5.5A1.5 1.5 0 0 1 3.5 4h3l1.5 2h4.5A1.5 1.5 0 0 1 14 7.5v4A1.5 1.5 0 0 1 12.5 13h-9A1.5 1.5 0 0 1 2 11.5v-6Z" />
  </Svg>
);

export const IconCopy = (props: IconProps) => (
  <Svg {...props}>
    <rect x="5" y="5" width="8" height="8" rx="1" />
    <path d="M11 3H4a1 1 0 0 0-1 1v7" />
  </Svg>
);

export const IconCheck = (props: IconProps) => (
  <Svg {...props}>
    <path d="m3 8.5 3.5 3.5L13 5" />
  </Svg>
);

export const IconTrash = (props: IconProps) => (
  <Svg {...props}>
    <path d="M3 5h10M6.5 5V3h3v2M5 5l.6 8h4.8L11 5" />
  </Svg>
);

export const IconLink = (props: IconProps) => (
  <Svg {...props}>
    <path d="M6.5 9.5 9.5 6.5" />
    <path d="M7 4.5 8.3 3.2a2.5 2.5 0 0 1 3.5 3.5L10.5 8" />
    <path d="M9 11.5 7.7 12.8a2.5 2.5 0 0 1-3.5-3.5L5.5 8" />
  </Svg>
);
