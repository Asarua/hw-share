import { ARK_POST, ARK_PROXY } from '../platform/Action'
import { webview } from '@kit.ArkWeb'
import { session } from '../platform/Session'
import { PAGE, WebBridge } from '../platform/WebBridge'

@Entry
@Component
struct Index {
  private controller: webview.WebviewController = new webview.WebviewController()
  private bridge: WebBridge = new WebBridge(this.controller)
  private initialized: boolean = session.context !== undefined

  aboutToAppear(): void {
    if (this.initialized) this.bridge.attach()
  }

  aboutToDisappear(): void {
    if (this.initialized) this.bridge.detach()
  }

  build() {
    Column() {
      if (!this.initialized) {
        Text('无法初始化 HW Share，请重启应用后再试。').padding(24)
      } else {
        Web({ src: $rawfile('web/index.html'), controller: this.controller })
          .width('100%')
          .height('100%')
          .javaScriptAccess(true)
          .fileAccess(false)
          .blockNetwork(true)
          .geolocationAccess(false)
          .multiWindowAccess(false)
          .javaScriptProxy({
            object: this.bridge,
            name: ARK_PROXY,
            methodList: [ARK_POST],
            controller: this.controller,
            permission: '{"javascriptProxyPermission":{"urlPermissionList":' +
              '[{"scheme":"resource","host":"rawfile","port":"","path":""}]}}'
          })
          .onLoadIntercept((event) => {
            return !event || !event.data.isMainFrame() || event.data.getRequestUrl() !== PAGE
          })
          .onPageBegin((event) => {
            this.bridge.navigate(event?.url ?? '')
          })
      }
    }
    .width('100%')
    .height('100%')
    .justifyContent(FlexAlign.Center)
  }
}
