import { $ } from '@wdio/globals'

/** Opens a saved project by name through the real "Open project" dialog flow. */
export async function openSavedProject(name: string) {
    await $('button*=Open project').click()
    await $(`button=${name}`).click()
}
