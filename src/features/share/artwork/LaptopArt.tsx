// Inline artwork keeps the discovery surface available offline.
export function LaptopArt() {
  return (
    <svg className="laptop-art" viewBox="0 0 224 150" fill="none" aria-hidden="true">
      <defs>
        <linearGradient id="shell" x2=".4" y2="1">
          <stop stopColor="#fafcff"/><stop offset=".48" stopColor="#d8e7ff"/><stop offset="1" stopColor="#95b5eb"/>
        </linearGradient>
        <linearGradient id="wall" x1=".2" x2=".8" y2="1">
          <stop stopColor="#94e7ff"/><stop offset=".53" stopColor="#448fff"/><stop offset="1" stopColor="#3659ef"/>
        </linearGradient>
        <linearGradient id="wave" x1=".3" x2=".66" y2="1">
          <stop stopColor="#d4ffff"/><stop offset=".5" stopColor="#78d7ff"/><stop offset="1" stopColor="#4382ff"/>
        </linearGradient>
        <linearGradient id="wave2" x1=".8" x2=".35" y2="1">
          <stop stopColor="#bcbaff"/><stop offset=".5" stopColor="#6081ff"/><stop offset="1" stopColor="#2457ed"/>
        </linearGradient>
        <linearGradient id="base" x2="1" y2="0">
          <stop stopColor="#8aafe8"/><stop offset=".07" stopColor="#ecf6ff"/>
          <stop offset=".28" stopColor="#bdd3fc"/><stop offset=".67" stopColor="#a4c3f5"/>
          <stop offset=".91" stopColor="#d5eaff"/><stop offset="1" stopColor="#749bee"/>
        </linearGradient>
        <clipPath id="display"><rect x="33" y="15" width="158" height="99" rx="6"/></clipPath>
        <radialGradient id="base-shadow"><stop stopColor="#3e6bdf" stopOpacity=".38"/><stop offset="1" stopColor="#467aea" stopOpacity="0"/></radialGradient>
      </defs>
      <ellipse cx="112" cy="133" rx="110" ry="12" fill="url(#base-shadow)"/>
      <rect x="25" y="7" width="174" height="117" rx="12" fill="url(#shell)" stroke="#9bbbf4"/>
      <rect x="28" y="10" width="168" height="110" rx="9" fill="#294882"/>
      <g clipPath="url(#display)">
        <path fill="url(#wall)" d="M33 15h158v99H33z"/>
        <path fill="url(#wave)" d="M14 104C70 89 97 106 141 35c17-26 55-18 76-23v118H10Z"/>
        <path fill="url(#wave2)" d="M14 107c75-7 102-16 151-50 27-18 43-18 48-17v81H14Z"/>
        <path fill="url(#wall)" opacity=".8" d="M20 119c46-20 114-13 184-51v55H20Z"/>
        <path d="M33 85c47 3 71-13 98-45s63-33 71-41v-9H30Z" fill="white" opacity=".1"/>
        <g stroke="white" strokeWidth="5" strokeLinecap="round" strokeLinejoin="round">
          <path d="M96 59h32l-9-8m9 8-9 7M128 74H96l9 8m-9-8 9-7"/>
        </g>
      </g>
      <circle cx="112" cy="12.6" r="1.1" fill="#0e2358"/>
      <path d="M25 119h174l15 7H10Z" fill="#eff8ff" stroke="#adccfa"/>
      <path d="M10 126h204q-1 7-12 7H22q-11 0-12-7Z" fill="url(#base)" stroke="#86ace9"/>
      <path d="M94 126h36q-1 3-5 3H99q-4 0-5-3Z" fill="#799fe0"/>
    </svg>
  )
}
