/** @type {import('tailwindcss').Config} */
export default {
  darkMode: "class",
  content: ["./index.html", "./ui/**/*.{ts,tsx}"],
  theme: {
    extend: {
      fontFamily: {
        sans: [
          '"Segoe UI Variable"',
          '"Segoe UI"',
          '"Microsoft YaHei UI"',
          '"Microsoft YaHei"',
          "-apple-system",
          "BlinkMacSystemFont",
          '"PingFang SC"',
          "sans-serif",
        ],
        mono: [
          '"Cascadia Mono"',
          '"JetBrains Mono"',
          "Consolas",
          '"SF Mono"',
          "monospace",
        ],
      },
    },
  },
  plugins: [],
};
