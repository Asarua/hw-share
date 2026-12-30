// All artwork is local so the webview can run completely offline.
export function NearbyArt({ active }: { active: boolean }) {
  return (
    <svg className={active ? 'nearby-art searching' : 'nearby-art'} viewBox="0 0 300 188" fill="none" aria-hidden="true">
      <defs>
        <linearGradient id="frame" x2=".65" y2="1">
          <stop stopColor="#93bbff" /><stop offset="1" stopColor="#3269e6" />
        </linearGradient>
        <linearGradient id="screen" x2=".6" y2="1">
          <stop stopColor="#f8fcff" /><stop offset="1" stopColor="#aed2ff" />
        </linearGradient>
        <linearGradient id="blue" x1=".2" x2="1" y2=".9">
          <stop stopColor="#60baff" /><stop offset=".6" stopColor="#3481ff" /><stop offset="1" stopColor="#295cf0" />
        </linearGradient>
        <radialGradient id="glow">
          <stop stopColor="#bdd9ff" stopOpacity=".68" /><stop offset="1" stopColor="#e0eeff" stopOpacity=".16" />
        </radialGradient>
      </defs>
      <circle cx="148" cy="101" r="86" fill="url(#glow)" />
      <g stroke="#b4d1ff">
        <ellipse cx="151" cy="137" rx="132" ry="42" strokeOpacity=".5"/>
        <ellipse cx="151" cy="137" rx="108" ry="32" fill="#dfedff" fillOpacity=".35"/>
        <ellipse cx="151" cy="137" rx="81" ry="23" fill="#d4e4ff" stroke="#cfdefc" />
        <path d="M45 94A110 110 0 0 1 254 94" strokeDasharray="3 7" strokeWidth="1.5"/>
      </g>
      <ellipse cx="154" cy="139" rx="67" ry="13" fill="#88b1fb" opacity=".32"/>
      <g transform="translate(72 54) skewY(-6)">
        <rect x="3" width="126" height="84" rx="9" fill="#2759cb"/>
        <rect width="126" height="84" rx="9" fill="url(#frame)" />
        <rect x="5" y="5" width="116" height="73" rx="5" fill="url(#screen)" stroke="#fff" />
        <path d="M5 57 64 5h44L29 78H9q-4 0-4-4Z" fill="#fff" opacity=".36"/>
        <path d="M0 82h129l20 17v3q0 4-5 4H26q-5 0-9-4L0 88Z" fill="url(#frame)"/>
        <path d="M0 82h128l20 16q2 3-4 3H26q-5 0-9-3Z" fill="#e2efff" stroke="#a7c5fb" />
        <path d="M13 85h110l9 7H22Z" fill="#a6c7ff" />
        <path d="M55 94h31l5 4H60Z" fill="#b8d3ff" />
        <g stroke="url(#blue)" strokeWidth="5" strokeLinecap="round" strokeLinejoin="round">
          <path d="M48 36h29l-8-8m8 8-8 8"/>
          <path d="M78 51H49l8 8m-8-8 8-8"/>
        </g>
      </g>
      <g transform="translate(194 81) rotate(8)">
        <rect x="-3" y="1" width="42" height="76" rx="9" fill="#255ecc"/>
        <rect width="42" height="76" rx="9" fill="url(#frame)" />
        <rect x="3" y="3" width="36" height="70" rx="6" fill="url(#blue)" stroke="#cae4ff"/>
        <path d="M17 7h8" stroke="#bfe6ff" strokeWidth="2" strokeLinecap="round"/>
        <path d="M14 68h14" stroke="white" strokeWidth="2" strokeLinecap="round"/>
        <g stroke="white" strokeLinecap="round" strokeWidth="2.3">
          <path className="signal signal-third" d="M10 34q11-10 22 0"/>
          <path className="signal signal-second" d="M14 38q7-6 14 0"/>
          <path className="signal" d="M18 42q3-2 6 0"/>
        </g>
        <circle cx="21" cy="46" r="1.7" fill="white"/>
      </g>
      <g className="satellites">
        <path d="m225 34 2.6 7.4L235 44l-7.4 2.6L225 54l-2.6-7.4L215 44l7.4-2.6Z" fill="#76b1ff"/>
        <path d="m52 60 2 5 5 2-5 2-2 5-2-5-5-2 5-2Z" fill="#61d2dd"/>
        <circle cx="52" cy="117" r="5" fill="#7caaff" />
        <circle cx="259" cy="114" r="4" fill="#66d6c5" />
        <circle cx="91" cy="30" r="3" fill="#8bccff" />
      </g>
    </svg>
  )
}

export function FolderArt() {
  return (
    <svg className="folder-art" viewBox="0 0 108 86" fill="none" aria-hidden="true">
      <defs>
        <linearGradient id="folder" x1=".1" y1="0" x2=".5" y2="1">
          <stop stopColor="#7fc5ff"/><stop offset="1" stopColor="#428aff"/>
        </linearGradient>
      </defs>
      <ellipse cx="55" cy="76" rx="39" ry="6" fill="#d4e6ff"/>
      <path d="M13 26q0-6 6-6h19l10 8h38q6 0 6 6v34H13Z" fill="#3776f2"/>
      <g transform="rotate(-10 44 36)">
        <rect x="23" y="10" width="43" height="49" rx="5" fill="#edf6ff" stroke="#c5ddff" />
        <path d="M30 20h24M30 26h16" stroke="#aacbff" strokeWidth="3" strokeLinecap="round"/>
      </g>
      <g transform="rotate(9 65 34)">
        <rect x="44" y="14" width="39" height="45" rx="5" fill="white" stroke="#c5ddff"/>
        <path d="M51 22h23M51 28h14" stroke="#94c3ff" strokeWidth="3" strokeLinecap="round"/>
      </g>
      <path d="M10 41q-1-6 5-6h78q6 0 5 6l-5 27q-1 6-7 6H22q-6 0-7-6Z" fill="url(#folder)" stroke="#7abaff"/>
      <path d="M54 46v17m-8.5-8.5h17" stroke="white" strokeWidth="3.5" strokeLinecap="round"/>
    </svg>
  )
}
