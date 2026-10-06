import { expect, $ } from '@wdio/globals'

describe('Open Project dialog', () => {
    it('lists every saved project by name', async () => {
        await $('button*=Open Project').click()

        await expect($('button=E2E Connected Project')).toBeDisplayed()
        await expect($('button=E2E Unreachable Project')).toBeDisplayed()
        await expect($('*=No saved projects yet.')).not.toExist()

        await $('button=×').click()
    })
})
