import { common } from '@kit.AbilityKit'
import native from 'libhwshare.so'

// The singleton UIAbility owns the service, independently of ArkWeb reloads.
class Session {
  context?: common.UIAbilityContext
  active: boolean = false
  generation: number = 0
  onVisibility?: () => void
  private resumePicker?: () => void

  initialize(context: common.UIAbilityContext): void {
    try {
      native.init(context.filesDir, context.cacheDir)
      this.generation++
      this.context = context
      this.active = true
    } catch {
      this.context = undefined
    }
  }

  visibility(active: boolean): void {
    if (!this.context) return
    if (active !== this.active) this.generation++
    this.active = active
    native.foreground(active)
    if (active) this.finishWait()
    this.onVisibility?.()
  }

  // A system picker can resolve immediately before the UIAbility resumes.
  // Wait for that transition before touching the granted document.
  async afterPicker(): Promise<void> {
    if (this.context && !this.active) {
      await new Promise<void>((resolve) => { this.resumePicker = () => resolve() })
    }
    if (!this.active) throw new Error('Window closed')
  }

  private finishWait(): void {
    this.resumePicker?.()
    this.resumePicker = undefined
  }

  close(): void {
    this.generation++
    this.active = false
    this.onVisibility?.()
    this.onVisibility = undefined
    this.finishWait()
    if (this.context) native.shutdown()
    this.context = undefined
  }
}

export const session = new Session()
