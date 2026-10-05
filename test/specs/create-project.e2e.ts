import { expect, $ } from '@wdio/globals'
import { fillConnection, openNewProjectDialog, testDb } from '../support/create-project.js'

describe('Create New Project dialog', () => {
    it('shows Connection failed and keeps Create project disabled for a bad connection', async () => {
        await openNewProjectDialog()
        await $('#project-name').setValue('E2E Should Not Be Created')
        // A reserved invalid TLD (RFC 2606) fails DNS resolution almost
        // instantly and consistently, unlike an unreachable host:port which
        // can hang for many seconds waiting on a TCP-level timeout.
        await fillConnection('nonexistent.invalid', '5432', 'kade', 'wrong')

        await $('button=Test connection').click()

        await expect($('span[aria-label="Connection failed"]')).toBeDisplayed()
        await expect($('p*=Could not connect to database')).toBeDisplayed()
        await expect($('button=Create project')).toBeDisabled()

        await $('button=×').click()
    })

    it('tests a real connection and creates the project', async () => {
        await openNewProjectDialog()
        await $('#project-name').setValue('E2E Created Project')
        await fillConnection(testDb.host, testDb.port, testDb.username, testDb.password)

        await $('button=Test connection').click()
        await expect($('span[aria-label="Connected"]')).toBeDisplayed()
        await expect($('button=Create project')).toBeEnabled()

        await $('button=Create project').click()

        await expect($('nav*=E2E Created Project')).toBeExisting()
        await expect($('nav span[title="Connected"]')).toBeDisplayed()
    })
})
