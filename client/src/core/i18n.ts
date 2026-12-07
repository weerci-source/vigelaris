import en from '../locales/en.json' with { type: 'json' }
import ru from '../locales/ru.json' with { type: 'json' }
import type { ApiError } from './types.js'

const dictionaries: Record<Language, Readonly<Record<keyof typeof ru, string>>> = { ru, en }
export type Language = 'ru' | 'en'
export type Translate = (key: keyof typeof ru, ...args: string[]) => string
const placeholder = /\{(\d+)\}/g

function interpolate(template: string, args: string[]): string {
  return template.replace(placeholder, (_, index: string) => args[Number(index)] ?? '')
}

export function translator(language: Language): Translate {
  return (key, ...args) => interpolate(dictionaries[language][key], args)
}

export function translateError(error: ApiError, language: Language): string {
  const dictionary: Readonly<Record<string, string>> = dictionaries[language]
  if (!Object.hasOwn(dictionary, error.key)) return dictionary.unknown_error

  const template = dictionary[error.key]
  const indices = new Set(Array.from(template.matchAll(placeholder), match => Number(match[1])))
  if (indices.size !== error.args.length || error.args.some((_, index) => !indices.has(index))) {
    return dictionary.unknown_error
  }
  return interpolate(template, error.args)
}
