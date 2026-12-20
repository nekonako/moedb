import DefaultTheme from 'vitepress/theme'
import type { Theme } from 'vitepress'
import InstallBlock from './components/InstallBlock.vue'
import TerminalDemo from './components/TerminalDemo.vue'
import FeatureStrip from './components/FeatureStrip.vue'
import './custom.css'

export default {
  extends: DefaultTheme,
  enhanceApp({ app }) {
    app.component('InstallBlock', InstallBlock)
    app.component('TerminalDemo', TerminalDemo)
    app.component('FeatureStrip', FeatureStrip)
  },
} satisfies Theme
