import { $ } from '@wdio/globals'

/** Opens a saved project by name through the real "Open Project" dialog flow. */
export async function openSavedProject(name: string) {
    await $('button*=Open Project').click()
    await $(`button=${name}`).click()
}
