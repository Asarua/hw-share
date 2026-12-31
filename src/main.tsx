import { createRoot } from 'react-dom/client'
import { createPort } from '@hw-share/host'
import { productName } from '../src-tauri/tauri.conf.json'
import App from './app/App'
import './styles/index.css'

// Vite selects a single native host at build time.
const port = createPort(productName)
createRoot(document.getElementById('root')!).render(<App port={port} productName={productName} />)
