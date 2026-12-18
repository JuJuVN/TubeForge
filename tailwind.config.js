/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{js,ts,jsx,tsx}"],
  theme: {
    extend: {
      colors: {
        app: {
          bg: "#0F0F11",
          surface: "#18181B",
          hover: "#1F1F23",
          border: "#27272A",
        },
        ink: {
          primary: "#F4F4F5",
          secondary: "#A1A1AA",
          disabled: "#52525B",
        },
        accent: {
          DEFAULT: "#E11D48",
          hover: "#BE123C",
          active: "#9F1239",
        },
        status: {
          queued: "#71717A",
          downloading: "#3B82F6",
          merging: "#F59E0B",
          done: "#22C55E",
          error: "#EF4444",
        },
      },
      fontFamily: {
        sans: [
          "Inter",
          "-apple-system",
          "BlinkMacSystemFont",
          "Segoe UI",
          "Roboto",
          "sans-serif",
        ],
        mono: [
          "JetBrains Mono",
          "Cascadia Code",
          "Fira Code",
          "ui-monospace",
          "SFMono-Regular",
          "Menlo",
          "Consolas",
          "monospace",
        ],
      },
    },
  },
  plugins: [],
};
