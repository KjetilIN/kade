import { browser } from '@wdio/globals'
import type { ChainablePromiseElement } from 'webdriverio'

/**
 * Sets a `<select>`'s value and fires a real `input` event.
 *
 * `selectByAttribute`/`selectByVisibleText` only fire a native `change`
 * event in this webview, which this app's `<select onchange=...>` handlers
 * don't listen for (they use `oninput`) — so a plain WebdriverIO select
 * never actually changes the app's state. Dispatching `input` directly
 * matches what the component listens for.
 */
export async function selectByValue(
    select: ChainablePromiseElement,
    value: string,
) {
    const el = await select
    await el.click()
    await browser.execute((element: HTMLSelectElement, newValue: string) => {
        element.value = newValue
        element.dispatchEvent(new Event('input', { bubbles: true }))
    }, el, value)
}
