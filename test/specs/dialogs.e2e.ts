import { expect, browser, $ } from '@wdio/globals'

// Regression coverage for the "always-mounted dialog backdrop silently
// swallows every click" bug: an invisible, full-viewport `.fixed.inset-0.z-50`
// overlay was kept mounted at all times (even with no dialog open) and ended
// up intercepting clicks meant for the "Open Project"/"New Project" buttons.
// `DialogHost` now renders nothing at all while no dialog is open, so this
// selector only ever exists in the DOM while a dialog is actually displayed.
const dialogBackdrop = () => $('.fixed.inset-0.z-50')
const dialogTitle = () => $('span.text-lg.font-bold')
const openProjectButton = () => $('button*=Open Project')
const newProjectButton = () => $('button*=New Project')

describe('home screen', () => {
    it('renders the title and both project buttons', async () => {
        await expect($('h1*=KADE')).toBeDisplayed()
        await expect(openProjectButton()).toBeDisplayed()
        await expect(newProjectButton()).toBeDisplayed()
        await expect(dialogBackdrop()).not.toExist()
    })

    it('opens the Open Project dialog on click', async () => {
        await openProjectButton().click()

        await expect(dialogBackdrop()).toBeDisplayed()
        await expect(dialogTitle()).toHaveText('Open Project')

        await $('button=×').click()
        await expect(dialogBackdrop()).not.toExist()
    })

    it('opens the New Project dialog with the expected form fields', async () => {
        await newProjectButton().click()

        await expect(dialogBackdrop()).toBeDisplayed()
        await expect(dialogTitle()).toHaveText('Create New Project')
        await expect($('#project-name')).toExist()
        await expect($('#project-description')).toExist()
        await expect($('#db-driver')).toExist()
        await expect($('#db-host')).toExist()
        await expect($('#db-port')).toExist()
        await expect($('#db-username')).toExist()
        await expect($('#db-password')).toExist()

        await $('button=×').click()
        await expect(dialogBackdrop()).not.toExist()
    })

    it('still responds to clicks after a dialog has been opened and closed', async () => {
        // This is the exact shape of the regression: after the dialog backdrop
        // is "closed" once, it must not keep sitting on top of the app
        // intercepting the next click.
        await openProjectButton().click()
        await expect(dialogBackdrop()).toBeDisplayed()
        await $('button=×').click()
        await expect(dialogBackdrop()).not.toExist()

        await newProjectButton().click()
        await expect(dialogBackdrop()).toBeDisplayed()
        await expect(dialogTitle()).toHaveText('Create New Project')
    })
})
