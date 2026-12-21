export declare class InputParser {
    isValid: boolean;
    isDate: boolean;
    formatting: string | null;
    isArray: boolean;
    parse(input: unknown): number | number[] | string[] | null;
}
