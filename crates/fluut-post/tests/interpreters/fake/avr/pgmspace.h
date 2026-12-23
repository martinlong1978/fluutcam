/* Stands in for the AVR header: program memory is memory here. */
#define PROGMEM
#define PSTR(s) (s)
#define pgm_read_byte(p) (*(p))
#define pgm_read_byte_near(p) (*(p))
